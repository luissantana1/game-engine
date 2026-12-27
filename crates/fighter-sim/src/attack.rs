//! Attacks (spec 007, T-621 and T-622): frame data, and which move an
//! attack press starts. The states themselves are `Action::Attack` (ground)
//! and `Action::Aerial`; [`crate::movement`] runs them.

use rollback_net::input::{INPUT_DOWN, INPUT_UP};

use crate::action::Action;
use crate::defaults::CharacterDef;
use crate::math::Facing;
use crate::movement::set_action;
use crate::state::Fighter;

/// The direction a move is bound to. Forward is either side: a ground
/// attack turns to face the held direction first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveInput {
    Neutral,
    Forward,
    Up,
    Down,
}

/// One move's frame data. It lasts `startup + active + recovery` frames,
/// counting the frame of the press as the first startup frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveDef {
    pub name: String,
    pub input: MoveInput,
    /// Used in the air (an aerial) rather than on the ground.
    pub aerial: bool,
    /// Frames before the move can hit.
    pub startup: u16,
    /// Frames it can hit.
    pub active: u16,
    /// Frames after that before the fighter can act again.
    pub recovery: u16,
    /// Landing lag when an aerial is cut short by landing (unused on the
    /// ground).
    pub landing_lag: u16,
}

/// The part of a move a frame belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovePhase {
    Startup,
    Active,
    Recovery,
}

impl MoveDef {
    pub fn total(&self) -> u16 {
        self.startup + self.active + self.recovery
    }

    /// The phase `action_frame` is in, or `None` once the move is over.
    pub fn phase(&self, action_frame: u16) -> Option<MovePhase> {
        if action_frame < self.startup {
            Some(MovePhase::Startup)
        } else if action_frame < self.startup + self.active {
            Some(MovePhase::Active)
        } else if action_frame < self.total() {
            Some(MovePhase::Recovery)
        } else {
            None
        }
    }
}

/// The move an attack press starts, as an index into `moves`. A held up or
/// down wins over a side, then neutral; if the character has no move for
/// any of those, its first move for the ground (or the air) comes out, so
/// the button always does something.
pub fn select_move(moves: &[MoveDef], aerial: bool, dir: i32, buttons: u32) -> Option<u8> {
    let up = buttons & INPUT_UP as u32 != 0;
    let down = buttons & INPUT_DOWN as u32 != 0;
    let find = |input: MoveInput| {
        moves
            .iter()
            .position(|m| m.aerial == aerial && m.input == input)
    };
    [
        (up && !down, MoveInput::Up),
        (down && !up, MoveInput::Down),
        (dir != 0, MoveInput::Forward),
        (true, MoveInput::Neutral),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .find_map(|(_, input)| find(input))
    .or_else(|| moves.iter().position(|m| m.aerial == aerial))
    .and_then(|i| u8::try_from(i).ok())
}

/// Start the move for this input, if the character has one. On the ground
/// the fighter turns to a held side; in the air facing never changes.
pub fn start(f: &mut Fighter, dir: i32, buttons: u32, c: &CharacterDef) -> bool {
    let Some(mv) = select_move(&c.moves, !f.grounded, dir, buttons) else {
        return false;
    };
    if f.grounded {
        if dir != 0 {
            f.facing = if dir < 0 { Facing::Left } else { Facing::Right };
        }
        set_action(f, Action::Attack { mv });
    } else {
        set_action(f, Action::Aerial { mv });
    }
    f.attack_id = f.attack_id.wrapping_add(1);
    true
}

/// The move a fighter is doing, if any.
pub fn current<'a>(f: &Fighter, c: &'a CharacterDef) -> Option<&'a MoveDef> {
    f.action
        .move_index()
        .and_then(|mv| c.moves.get(mv as usize))
}

/// Whether the fighter's move has run its course (or doesn't exist).
pub fn finished(f: &Fighter, c: &CharacterDef) -> bool {
    current(f, c).is_none_or(|m| f.action_frame >= m.total())
}
