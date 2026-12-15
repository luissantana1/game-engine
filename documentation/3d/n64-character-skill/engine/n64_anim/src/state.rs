//! Runtime for `<character>.states.json`: parameters, conditions, transitions
//! with cross-fades, `after_event` gates and `end` transitions.

use crate::model::{Character, Pose};
use crate::player::{ClipPlayer, FiredEvent};
use glam::Vec3;
use serde::Deserialize;
use std::collections::HashMap;

/// Triggers stay armed this long, so a button pressed slightly before a
/// cancel window still counts.
pub const TRIGGER_BUFFER: f32 = 0.15;

#[derive(Deserialize, Debug)]
pub struct StatesFile {
    pub character: String,
    pub glb: String,
    pub parameters: HashMap<String, String>,
    pub default: String,
    pub states: HashMap<String, StateDef>,
    pub transitions: Vec<TransitionDef>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct StateDef {
    pub clip: String,
    pub rate_param: Option<String>,
    pub reference_speed: Option<f32>,
    pub rate_min: Option<f32>,
    pub rate_max: Option<f32>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize, Debug, Clone)]
pub struct TransitionDef {
    pub from: OneOrMany,
    pub to: String,
    pub when: String,
    #[serde(default)]
    pub blend: f32,
    pub after_event: Option<String>,
}

#[derive(Clone, Debug)]
enum Term {
    End,
    Flag { name: String, negate: bool },
    Compare { name: String, op: String, value: f32 },
}

fn parse_condition(s: &str) -> Result<Vec<Term>, String> {
    s.split("&&")
        .map(|t| {
            let t = t.trim();
            if t == "end" {
                return Ok(Term::End);
            }
            for op in ["<=", ">=", "==", "!=", "<", ">"] {
                if let Some((a, b)) = t.split_once(op) {
                    let value = b.trim().parse::<f32>().map_err(|_| format!("bad number in '{t}'"))?;
                    return Ok(Term::Compare { name: a.trim().to_string(), op: op.to_string(), value });
                }
            }
            match t.strip_prefix('!') {
                Some(n) => Ok(Term::Flag { name: n.trim().to_string(), negate: true }),
                None => Ok(Term::Flag { name: t.to_string(), negate: false }),
            }
        })
        .collect()
}

#[derive(Clone, Debug)]
struct Transition {
    from: Vec<usize>,
    to: usize,
    when: Vec<Term>,
    blend: f32,
    after_event_t: Vec<Option<f32>>, // per state index: time of the gate event in that state's clip
}

#[derive(Clone, Debug)]
pub enum Param {
    Float(f32),
    Bool(bool),
    /// Seconds left before the trigger expires (0 = not set).
    Trigger(f32),
}

/// Result of one `update`.
#[derive(Debug, Default)]
pub struct Output {
    /// Events that fired this frame, in order.
    pub events: Vec<FiredEvent>,
    /// Root-motion translation to apply to the character this frame (model space).
    pub root_delta: Vec3,
    /// Set when the state changed this frame: (from, to).
    pub changed: Option<(String, String)>,
}

pub struct StateMachine {
    pub state_names: Vec<String>,
    states: Vec<StateDef>,
    state_clip: Vec<usize>,
    transitions: Vec<Transition>,
    pub params: HashMap<String, Param>,
    pub current: usize,
    player: ClipPlayer,
    fading: Option<(ClipPlayer, f32, f32)>, // previous player, elapsed, duration
    scratch: Pose,
}

impl StateMachine {
    pub fn new(ch: &Character, json: &str) -> Result<Self, String> {
        let f: StatesFile = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut state_names: Vec<String> = f.states.keys().cloned().collect();
        state_names.sort();
        let idx = |n: &str| state_names.iter().position(|s| s == n).ok_or(format!("unknown state '{n}'"));
        let states: Vec<StateDef> = state_names.iter().map(|n| f.states[n].clone()).collect();
        let state_clip = states
            .iter()
            .map(|s| ch.clip(&s.clip).ok_or(format!("clip '{}' not in glb", s.clip)))
            .collect::<Result<Vec<_>, _>>()?;
        let mut transitions = vec![];
        for t in &f.transitions {
            let from_names = match &t.from {
                OneOrMany::One(s) => vec![s.clone()],
                OneOrMany::Many(v) => v.clone(),
            };
            let from = from_names.iter().map(|n| idx(n)).collect::<Result<Vec<_>, _>>()?;
            let after_event_t = (0..states.len())
                .map(|si| {
                    t.after_event.as_ref().and_then(|ev| {
                        ch.clips[state_clip[si]].events.iter().find(|e| &e.name == ev).map(|e| e.t)
                    })
                })
                .collect();
            transitions.push(Transition { from, to: idx(&t.to)?, when: parse_condition(&t.when)?, blend: t.blend, after_event_t });
        }
        let params = f
            .parameters
            .iter()
            .map(|(k, v)| {
                let p = match v.as_str() {
                    "float" => Param::Float(0.0),
                    "bool" => Param::Bool(false),
                    _ => Param::Trigger(0.0),
                };
                (k.clone(), p)
            })
            .collect();
        let current = idx(&f.default)?;
        Ok(StateMachine {
            player: ClipPlayer::new(state_clip[current]),
            state_names,
            states,
            state_clip,
            transitions,
            params,
            current,
            fading: None,
            scratch: Pose::rest(&ch.skeleton),
        })
    }

    pub fn set_float(&mut self, n: &str, v: f32) {
        self.params.insert(n.into(), Param::Float(v));
    }
    pub fn set_bool(&mut self, n: &str, v: bool) {
        self.params.insert(n.into(), Param::Bool(v));
    }
    pub fn fire(&mut self, n: &str) {
        self.params.insert(n.into(), Param::Trigger(TRIGGER_BUFFER));
    }
    pub fn state(&self) -> &str {
        &self.state_names[self.current]
    }
    /// Current time in the active state's clip.
    pub fn time(&self) -> f32 {
        self.player.time
    }

    fn term_true(&self, t: &Term) -> bool {
        match t {
            Term::End => self.player.finished,
            Term::Flag { name, negate } => {
                let v = match self.params.get(name) {
                    Some(Param::Bool(b)) => *b,
                    Some(Param::Trigger(left)) => *left > 0.0,
                    _ => false,
                };
                v != *negate
            }
            Term::Compare { name, op, value } => {
                let x = match self.params.get(name) {
                    Some(Param::Float(f)) => *f,
                    _ => return false,
                };
                match op.as_str() {
                    "<" => x < *value,
                    "<=" => x <= *value,
                    ">" => x > *value,
                    ">=" => x >= *value,
                    "==" => x == *value,
                    _ => x != *value,
                }
            }
        }
    }

    /// Advance the machine by `dt` seconds.
    pub fn update(&mut self, ch: &Character, dt: f32) -> Output {
        let mut out = Output::default();
        // playback rate from a speed parameter (walk cycles)
        let def = &self.states[self.current];
        if let (Some(p), Some(r)) = (&def.rate_param, def.reference_speed) {
            if let Some(Param::Float(v)) = self.params.get(p) {
                self.player.rate = (v / r).clamp(def.rate_min.unwrap_or(0.5), def.rate_max.unwrap_or(2.0));
            }
        }
        out.root_delta = self.player.advance(ch, dt, &mut out.events);
        if let Some((prev, elapsed, dur)) = &mut self.fading {
            let mut ignored = vec![];
            prev.advance(ch, dt, &mut ignored);
            *elapsed += dt;
            if *elapsed >= *dur {
                self.fading = None;
            }
        }
        // first matching transition wins
        let pick = self.transitions.iter().find(|t| {
            t.from.contains(&self.current)
                && t.after_event_t[self.current].is_none_or(|et| self.player.time >= et)
                && t.when.iter().all(|term| self.term_true(term))
        });
        if let Some(t) = pick.cloned() {
            for term in &t.when {
                if let Term::Flag { name, negate: false } = term {
                    if let Some(Param::Trigger(_)) = self.params.get(name) {
                        self.params.insert(name.clone(), Param::Trigger(0.0)); // consume
                    }
                }
            }
            let from = self.state_names[self.current].clone();
            let old = std::mem::replace(&mut self.player, ClipPlayer::new(self.state_clip[t.to]));
            self.fading = if t.blend > 0.0 { Some((old, 0.0, t.blend)) } else { None };
            self.current = t.to;
            out.root_delta += self.player.advance(ch, 0.0, &mut out.events); // fires t=0 events
            out.changed = Some((from, self.state_names[t.to].clone()));
        }
        for p in self.params.values_mut() {
            if let Param::Trigger(left) = p {
                *left = (*left - dt).max(0.0);
            }
        }
        out
    }

    /// Current local pose, including any cross-fade.
    pub fn pose(&mut self, ch: &Character, out: &mut Pose) {
        self.player.pose(ch, out); // out = current state's pose
        if let Some((prev, elapsed, dur)) = &self.fading {
            prev.pose(ch, &mut self.scratch); // scratch = previous state's pose
            let w = (elapsed / dur).clamp(0.0, 1.0);
            let w = w * w * (3.0 - 2.0 * w); // smoothstep
            let current = out.clone();
            out.clone_from(&self.scratch);
            out.blend(&current, w); // previous -> current
        }
    }
}
