//! Grabs and throws, after Melee's rules (our own numbers): what beats a
//! shield.
//!
//! - **Grab**: attack while shielding, or shield and attack together. Slow
//!   to recover from a miss. It takes hold of a fighter in reach, shield or
//!   not, unless they can't be hit (a dodge).
//! - **Hold**: attack hits the held fighter for a little damage; a
//!   direction throws them that way. They break free after a while: longer
//!   the more damage they have, sooner the more they press.
//!
//! The holder and the held fighter each know the other (`Fighter::partner`)
//! and [`resolve`] keeps the two in step, once per frame after hits.

use std::cmp::Reverse;

use rollback_net::input::{INPUT_ATTACK, INPUT_DOWN, INPUT_UP};

use serde::{Deserialize, Serialize};

use crate::action::Action;
use crate::combat::{self, CombatRules};
use crate::defaults::{CharacterDef, of};
use crate::fx::{Fx, Vec2Fx};
use crate::math::Aabb;
use crate::movement::{self, set_action};
use crate::state::Fighter;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThrowDir {
    Forward,
    Back,
    Up,
    Down,
}

/// One throw. Speeds and angle as in `HitboxDef`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThrowDef {
    /// Frame the held fighter is let go, and frames in all.
    pub release: u16,
    pub frames: u16,
    pub damage: Fx,
    pub base_knockback: Fx,
    pub knockback_scaling: Fx,
    /// 0 = the way it is thrown (behind the thrower for a back throw).
    pub angle_deg: u16,
    /// Where the held fighter is carried, relative to the thrower facing
    /// right: points at given frames, in straight lines from the hold.
    pub path: Vec<(u16, Vec2Fx)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrabDef {
    /// Frame data of the grab: it can catch in its active frames.
    pub startup: u16,
    pub active: u16,
    pub recovery: u16,
    /// What it reaches, relative to the position, facing right.
    pub reach: Aabb,
    /// How far in front the fighter is held.
    pub hold_distance: Fx,
    /// Frames after catching before the holder can do anything.
    pub catch_frames: u16,
    /// Hitting the held fighter.
    pub pummel_frames: u16,
    pub pummel_hit: u16,
    pub pummel_damage: Fx,
    /// Frames until they break free: `escape_base` + their damage times
    /// `escape_per_damage`, less `escape_per_press` for each new press.
    pub escape_base: u16,
    pub escape_per_damage: Fx,
    pub escape_per_press: u16,
    /// Breaking free: both stagger this long, pushed apart at this speed.
    pub release_frames: u16,
    pub release_speed: Fx,
    pub forward: ThrowDef,
    pub back: ThrowDef,
    pub up: ThrowDef,
    pub down: ThrowDef,
}

impl Default for GrabDef {
    fn default() -> Self {
        let r = Fx::from_ratio;
        let at = |frame: u16, x: i32, y: i32| (frame, Vec2Fx::new(r(x, 100), r(y, 100)));
        GrabDef {
            startup: 6,
            active: 3,
            recovery: 21,
            reach: Aabb::new(
                Vec2Fx::new(r(33, 100), r(55, 100)),
                Vec2Fx::new(r(27, 100), r(20, 100)),
            ),
            hold_distance: r(42, 100),
            catch_frames: 8,
            pummel_frames: 20,
            pummel_hit: 8,
            pummel_damage: Fx::from_int(2),
            escape_base: 90,
            escape_per_damage: Fx::ONE,
            escape_per_press: 6,
            release_frames: 24,
            release_speed: r(5, 100),
            // A shove: sends them off, toward a ledge.
            forward: ThrowDef {
                release: 12,
                frames: 30,
                damage: Fx::from_int(8),
                base_knockback: r(85, 1000),
                knockback_scaling: r(13, 10_000),
                angle_deg: 40,
                path: vec![at(7, 28, 4), at(12, 50, 8)],
            },
            // Over the head and away: the strongest, and the slowest.
            back: ThrowDef {
                release: 18,
                frames: 38,
                damage: Fx::from_int(10),
                base_knockback: r(85, 1000),
                knockback_scaling: r(17, 10_000),
                angle_deg: 42,
                path: vec![at(6, 40, 12), at(12, 0, 66), at(18, -52, 20)],
            },
            // Straight up, for an aerial to follow.
            up: ThrowDef {
                release: 12,
                frames: 30,
                damage: Fx::from_int(6),
                base_knockback: r(110, 1000),
                knockback_scaling: r(11, 10_000),
                angle_deg: 88,
                path: vec![at(6, 38, 0), at(12, 6, 56)],
            },
            // Onto the floor, bouncing up close by.
            down: ThrowDef {
                release: 16,
                frames: 32,
                damage: Fx::from_int(5),
                base_knockback: r(90, 1000),
                knockback_scaling: r(6, 10_000),
                angle_deg: 76,
                path: vec![at(8, 34, 34), at(12, 42, 0), at(16, 42, 0)],
            },
        }
    }
}

impl GrabDef {
    pub fn throw(&self, dir: ThrowDir) -> &ThrowDef {
        match dir {
            ThrowDir::Forward => &self.forward,
            ThrowDir::Back => &self.back,
            ThrowDir::Up => &self.up,
            ThrowDir::Down => &self.down,
        }
    }

    pub fn total(&self) -> u16 {
        self.startup + self.active + self.recovery
    }
}

/// Start a grab on the ground.
pub fn start(f: &mut Fighter) {
    set_action(f, Action::Grab);
}

/// The area a grab catches this frame, in the world.
pub fn reach(f: &Fighter, c: &CharacterDef) -> Option<Aabb> {
    let g = &c.grab;
    let active = f.action == Action::Grab
        && f.action_frame >= g.startup
        && f.action_frame < g.startup + g.active;
    active.then(|| g.reach.mirrored(f.facing).translated(f.position))
}

/// Holding someone, or being held.
fn holds(f: &Fighter) -> bool {
    matches!(
        f.action,
        Action::Hold | Action::Pummel | Action::Throw { .. }
    )
}

fn held(f: &Fighter) -> bool {
    matches!(f.action, Action::Grabbed | Action::Thrown)
}

/// One frame of holding, throwing or being held. Returns whether it
/// handled the frame; otherwise the fighter moves normally.
pub fn step(f: &mut Fighter, buttons: u32, pressed: u32, c: &CharacterDef) -> bool {
    if !holds(f) && !held(f) {
        return false;
    }
    let g = &c.grab;
    let next = f.action_frame.saturating_add(1);
    match f.action {
        Action::Hold => {
            // As on a ledge, only new presses count, and ones made while
            // still catching wait: running in with a side held doesn't
            // throw at once.
            if pressed != 0 {
                f.queued_presses = pressed;
            }
            if next >= g.catch_frames {
                let wanted = std::mem::take(&mut f.queued_presses);
                if let Some(action) = choose(f, wanted) {
                    set_action(f, action);
                    movement::track(f, buttons, pressed);
                    // The press that throws isn't also a fast fall.
                    f.down_flick_frames = movement::USED_UP;
                    return true;
                }
            }
        }
        Action::Pummel => {
            if pressed != 0 {
                f.queued_presses = pressed;
            }
            if next >= g.pummel_frames {
                // Back to holding, past the catch.
                f.action = Action::Hold;
                f.action_frame = g.catch_frames;
                movement::track(f, buttons, pressed);
                return true;
            }
        }
        Action::Throw { dir } if next >= g.throw(dir).frames => {
            // Over: free to act on this very frame.
            set_action(f, Action::Idle);
            return false;
        }
        Action::Grabbed => {
            let mash = if pressed != 0 { g.escape_per_press } else { 0 };
            f.held_frames = f.held_frames.saturating_sub(1 + mash);
        }
        _ => {}
    }
    f.action_frame = next;
    movement::track(f, buttons, pressed);
    true
}

/// What a holder does with these presses. A direction wins over attack.
fn choose(f: &Fighter, pressed: u32) -> Option<Action> {
    let has = |b: u16| pressed & b as u32 != 0;
    let side = movement::horizontal(pressed);
    let dir = if has(INPUT_UP) {
        ThrowDir::Up
    } else if has(INPUT_DOWN) {
        ThrowDir::Down
    } else if side == f.facing.sign() {
        ThrowDir::Forward
    } else if side != 0 {
        ThrowDir::Back
    } else {
        return has(INPUT_ATTACK).then_some(Action::Pummel);
    };
    Some(Action::Throw { dir })
}

/// Where a throw carries the held fighter on `frame`, relative to the
/// thrower facing right.
fn carried(t: &ThrowDef, frame: u16, hold: Fx) -> Vec2Fx {
    let mut from = (0, Vec2Fx::new(hold, Fx::ZERO));
    for &(at, point) in &t.path {
        if frame < at {
            let k = Fx::from_ratio((frame - from.0) as i32, (at - from.0) as i32);
            return from.1 + (point - from.1) * k;
        }
        from = (at, point);
    }
    from.1
}

/// Break the two apart: both stagger back.
fn part(a: &mut Fighter, b: &mut Fighter, cast: &[CharacterDef]) {
    let away = if a.position.x == b.position.x {
        a.facing.sign()
    } else {
        (b.position.x - a.position.x).signum().to_int()
    };
    for (f, dir) in [(a, -away), (b, away)] {
        f.partner = 0;
        set_action(f, Action::GrabRelease);
        f.velocity = Vec2Fx::new(of(cast, f).grab.release_speed * dir, Fx::ZERO);
    }
}

/// Two different fighters at once.
fn pair(fighters: &mut [Fighter], a: usize, b: usize) -> (&mut Fighter, &mut Fighter) {
    if a < b {
        let (lo, hi) = fighters.split_at_mut(b);
        (&mut lo[a], &mut hi[0])
    } else {
        let (lo, hi) = fighters.split_at_mut(a);
        (&mut hi[0], &mut lo[b])
    }
}

/// After everyone has moved and been hit: carry held fighters along, hit
/// and throw them, let them break free, and take hold of new ones.
/// `fighters` is in player order.
pub fn resolve(fighters: &mut [Fighter], cast: &[CharacterDef], r: &CombatRules) {
    settle(fighters, cast);
    for h in 0..fighters.len() {
        if holds(&fighters[h])
            && let Some(v) = partner(fighters, h)
        {
            let (holder, victim) = pair(fighters, h, v);
            carry(holder, victim, cast, r);
        }
    }
    catch(fighters, cast);
}

fn partner(fighters: &[Fighter], i: usize) -> Option<usize> {
    let player = fighters[i].partner.checked_sub(1)?;
    fighters.iter().position(|f| f.player == player)
}

/// A hit (or leaving the arena) can end one side of a hold: free the other.
fn settle(fighters: &mut [Fighter], cast: &[CharacterDef]) {
    // Swung up off the floor by a throw that is now over.
    let lifted: Vec<bool> = (0..fighters.len())
        .map(|i| {
            fighters[i].grounded
                && !holds(&fighters[i])
                && partner(fighters, i)
                    .is_some_and(|p| fighters[i].position.y > fighters[p].position.y)
        })
        .collect();
    let broken: Vec<bool> = (0..fighters.len())
        .map(|i| {
            partner(fighters, i).is_none_or(|p| {
                let (f, other) = (&fighters[i], &fighters[p]);
                other.partner != f.player + 1
                    || !(holds(f) && held(other) || held(f) && holds(other))
            })
        })
        .collect();
    for ((f, broken), lifted) in fighters.iter_mut().zip(broken).zip(lifted) {
        if !broken {
            continue;
        }
        f.partner = 0;
        if lifted {
            f.grounded = false;
            f.jumps_left = of(cast, f).max_jumps.saturating_sub(1);
            if held(f) {
                f.velocity = Vec2Fx::ZERO;
                set_action(f, Action::Fall);
            }
        }
        // (A throw goes on after letting go.)
        if held(f) || matches!(f.action, Action::Hold | Action::Pummel) {
            f.velocity = Vec2Fx::ZERO;
            set_action(f, Action::GrabRelease);
        }
    }
}

fn carry(holder: &mut Fighter, victim: &mut Fighter, cast: &[CharacterDef], r: &CombatRules) {
    let g = &of(cast, holder).grab;
    let place = |victim: &mut Fighter, at: Vec2Fx| {
        victim.position = holder.position + Vec2Fx::new(at.x * holder.facing.sign(), at.y);
    };
    let Action::Throw { dir } = holder.action else {
        if victim.held_frames == 0 {
            part(holder, victim, cast);
        } else if holder.action == Action::Pummel && holder.action_frame == g.pummel_hit {
            victim.damage = (victim.damage + g.pummel_damage).min(r.max_damage);
        }
        return;
    };
    let t = g.throw(dir);
    if victim.action != Action::Thrown {
        set_action(victim, Action::Thrown);
    }
    place(victim, carried(t, holder.action_frame, g.hold_distance));
    if holder.action_frame < t.release {
        return;
    }
    holder.partner = 0;
    victim.partner = 0;
    holder.combo = holder.combo.saturating_add(1);
    victim.damage = (victim.damage + t.damage).min(r.max_damage);
    let lag = combat::hitlag(t.damage, r);
    holder.hitlag = lag;
    victim.hitlag = lag;
    let speed = combat::launch_speed(
        t.base_knockback,
        t.knockback_scaling,
        victim.damage,
        of(cast, victim).weight,
        r,
    );
    let facing = if dir == ThrowDir::Back {
        holder.facing.flipped()
    } else {
        holder.facing
    };
    combat::launch(victim, speed, t.angle_deg, facing, r);
}

/// Whether a grab can take hold of `f`.
fn can_be_grabbed(f: &Fighter, c: &CharacterDef) -> bool {
    f.invulnerable == 0
        && f.hitlag == 0
        && !holds(f)
        && !held(f)
        && !matches!(f.action, Action::LedgeHang | Action::Defeated)
        // Not while still climbing up.
        && (f.grounded || c.ledge.get_up(f.action).is_none())
}

/// Take hold of the closest fighter in reach. Two grabbing each other on
/// the same frame push each other off; two grabbing a third, the closer
/// one gets them (the first in player order on a tie).
fn catch(fighters: &mut [Fighter], cast: &[CharacterDef]) {
    let mut catches: Vec<(Fx, usize, usize)> = Vec::new();
    for (a, grabber) in fighters.iter().enumerate() {
        let Some(area) = reach(grabber, of(cast, grabber)).filter(|_| grabber.hitlag == 0) else {
            continue;
        };
        let closest = fighters
            .iter()
            .enumerate()
            .filter(|(t, target)| {
                let c = of(cast, target);
                *t != a && can_be_grabbed(target, c) && area.overlaps(&combat::hurtbox(target, c))
            })
            .map(|(t, target)| ((target.position.x - grabber.position.x).abs(), a, t))
            .min_by_key(|(distance, _, t)| (*distance, *t));
        catches.extend(closest);
    }
    let mutual = |a: usize, t: usize| catches.iter().any(|(_, a2, t2)| (*a2, *t2) == (t, a));
    let mut order = catches.clone();
    order.sort_by_key(|(distance, a, t)| (Reverse(mutual(*a, *t)), *distance, *a));
    let mut busy = vec![false; fighters.len()];
    for (_, a, t) in order {
        if busy[a] || busy[t] {
            continue;
        }
        (busy[a], busy[t]) = (true, true);
        let (holder, victim) = pair(fighters, a, t);
        if mutual(a, t) {
            part(holder, victim, cast);
        } else {
            take(holder, victim, cast);
        }
    }
}

fn take(holder: &mut Fighter, victim: &mut Fighter, cast: &[CharacterDef]) {
    let g = &of(cast, holder).grab;
    let c = of(cast, victim);
    if victim.action != Action::Hitstun {
        holder.combo = 0;
    }
    set_action(holder, Action::Hold);
    set_action(victim, Action::Grabbed);
    holder.partner = victim.player + 1;
    victim.partner = holder.player + 1;
    for f in [&mut *holder, &mut *victim] {
        f.velocity = Vec2Fx::ZERO;
        f.queued_presses = 0;
    }
    victim.facing = holder.facing.flipped();
    victim.position =
        holder.position + Vec2Fx::new(g.hold_distance * holder.facing.sign(), Fx::ZERO);
    victim.grounded = true;
    victim.ground = holder.ground;
    victim.jumps_left = c.max_jumps;
    victim.ecb = c.ecb_ground;
    victim.ecb_lock = 0;
    victim.skip_platform = 0;
    victim.ledge_used = false;
    victim.fast_falling = false;
    victim.shield_stun = 0;
    victim.hitstun = 0;
    let extra = (victim.damage * g.escape_per_damage).to_int().max(0) as u16;
    victim.held_frames = g.escape_base.saturating_add(extra);
}
