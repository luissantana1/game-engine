//! Random players for the determinism and online tests.
#![allow(dead_code)] // Each test file uses a part.

use ecs_core::world::World;
use fighter_sim::{Fighter, MatchState, Rules};
use rollback_net::input::*;

/// What a player holds, and for how many frames, one after the other.
pub type Script = Vec<(u32, u16)>;

const DIRECTIONS: [u16; 12] = [
    0,
    INPUT_LEFT,
    INPUT_RIGHT,
    INPUT_LEFT,
    INPUT_RIGHT,
    INPUT_UP,
    INPUT_DOWN,
    INPUT_DOWN | INPUT_DOWN_FLICK,
    INPUT_UP | INPUT_LEFT,
    INPUT_UP | INPUT_RIGHT,
    INPUT_DOWN | INPUT_RIGHT,
    INPUT_LEFT | INPUT_RIGHT,
];
const ACTIONS: [u16; 9] = [
    0,
    0,
    0,
    INPUT_ATTACK,
    INPUT_JUMP,
    INPUT_SHIELD,
    INPUT_SHIELD | INPUT_ATTACK,
    INPUT_WALK,
    INPUT_JUMP | INPUT_ATTACK,
];

/// The held buttons for two random numbers: things players do, rather than
/// any mix of nine bits (mostly shield with everything else).
pub fn hold(direction: usize, action: usize) -> u32 {
    (DIRECTIONS[direction % DIRECTIONS.len()] | ACTIONS[action % ACTIONS.len()]) as u32
}

/// A small random number generator (SplitMix64), so a seed always gives
/// the same match.
pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) % n
    }

    /// `frames` frames of buttons.
    pub fn buttons(&mut self, frames: usize) -> Vec<u32> {
        let mut out = Vec::with_capacity(frames + 60);
        while out.len() < frames {
            let held = hold(self.below(1 << 20) as usize, self.below(1 << 20) as usize);
            // Mostly taps and short holds, now and then a long one.
            let n = match self.below(12) {
                0 => 20 + self.below(40),
                _ => 1 + self.below(16),
            };
            out.extend(std::iter::repeat_n(held, n as usize));
        }
        out.truncate(frames);
        out
    }
}

/// The default rules with a short countdown.
pub fn rules() -> Rules {
    let mut rules = Rules::default();
    rules.flow.countdown_frames = 5;
    rules
}

pub fn state(world: &World) -> (MatchState, Vec<Fighter>) {
    let m = *world.query::<MatchState>().next().expect("a match").1;
    let mut fighters: Vec<Fighter> = world.query::<Fighter>().map(|(_, f)| *f).collect();
    fighters.sort_by_key(|f| f.player);
    (m, fighters)
}
