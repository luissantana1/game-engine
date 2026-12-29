//! The match around the fighting (spec 007, T-642): a countdown, leaving the arena
//! costs a stock (a life), the last fighter standing wins, and a press
//! starts a rematch.

use rollback_net::input::{INPUT_ATTACK, INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT, pressed};

use crate::action::Action;
use crate::defaults::of;
use crate::fx::Vec2Fx;
use crate::movement::set_action;
use crate::sim::Rules;
use crate::stage;
use crate::state::{Fighter, MatchPhase, MatchState};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchRules {
    /// Lives each fighter starts with.
    pub stocks: u8,
    /// Frames after the match ends before a press starts a rematch, so
    /// mashing in the last exchange doesn't skip the result.
    pub rematch_delay_frames: u16,
    /// "3, 2, 1": frames nobody can move at the start of a match. Skipped
    /// when alone (practice).
    pub countdown_frames: u16,
}

impl Default for MatchRules {
    fn default() -> Self {
        MatchRules {
            stocks: 3,
            rematch_delay_frames: 60,
            countdown_frames: 135, // 0.75 s per number
        }
    }
}

/// A fighter at the start of a match.
pub fn new_fighter(player: u8, rules: &Rules) -> Fighter {
    let mut f = Fighter {
        player,
        stocks: rules.flow.stocks,
        ..Default::default()
    };
    let c = of(&rules.characters, &f);
    stage::respawn(&mut f, c, &rules.stage);
    f
}

/// The phase a match (or rematch) begins in.
pub fn first_phase(players: usize, rules: &Rules) -> MatchPhase {
    if players > 1 && rules.flow.countdown_frames > 0 {
        MatchPhase::Countdown
    } else {
        MatchPhase::Playing
    }
}

/// `Fighter::prev_buttons` for the next frame. On the last frame of the
/// countdown the directions are left out: one already held at "GO!" then
/// counts as a new press, so the fighter dashes off rather than walking.
pub fn remembered_buttons(m: &MatchState, held: u32, rules: &Rules) -> u32 {
    let going =
        m.phase == MatchPhase::Countdown && m.phase_frames + 1 >= rules.flow.countdown_frames;
    if going {
        held & !((INPUT_LEFT | INPUT_RIGHT) as u32)
    } else {
        held
    }
}

/// After everyone has moved and been hit: fighters outside the arena lose
/// a stock and come back, or are out; one or none left ends the match.
/// Alone, stocks aren't counted (practice), nor once the match is over.
pub fn end_frame(m: &mut MatchState, fighters: &mut [Fighter], rules: &Rules) {
    let counting = m.phase == MatchPhase::Playing && fighters.len() > 1;
    for f in fighters.iter_mut() {
        if f.action == Action::Defeated || !stage::outside_blast_zone(f, &rules.stage) {
            continue;
        }
        if counting {
            f.stocks = f.stocks.saturating_sub(1);
        }
        let c = of(&rules.characters, f);
        stage::respawn(f, c, &rules.stage);
        f.invulnerable = rules.combat.respawn_invulnerable_frames;
        if counting && f.stocks == 0 {
            f.invulnerable = 0;
            f.velocity = Vec2Fx::ZERO;
            set_action(f, Action::Defeated);
        }
    }

    m.phase_frames = m.phase_frames.saturating_add(1);
    if m.phase == MatchPhase::Countdown && m.phase_frames >= rules.flow.countdown_frames {
        m.phase = MatchPhase::Playing;
        m.phase_frames = 0;
    }
    if counting {
        let mut left = fighters.iter().filter(|f| f.action != Action::Defeated);
        let (first, second) = (left.next(), left.next());
        if second.is_none() {
            m.phase = MatchPhase::Finished {
                winner: first.map(|f| f.player),
            };
            m.phase_frames = 0;
        }
    }
}

/// Once the match is over: whether anyone asks for a rematch this frame.
pub fn wants_rematch(m: &MatchState, fighters: &[Fighter], buttons: &[u32], rules: &Rules) -> bool {
    const START: u32 = (INPUT_ATTACK | INPUT_JUMP) as u32;
    matches!(m.phase, MatchPhase::Finished { .. })
        && m.phase_frames >= rules.flow.rematch_delay_frames
        && fighters.iter().any(|f| {
            let b = buttons.get(f.player as usize).copied().unwrap_or(0);
            pressed(b, f.prev_buttons) & START != 0
        })
}
