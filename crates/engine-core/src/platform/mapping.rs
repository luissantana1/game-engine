//! Gamepad state -> rollback input bits. Pure, so it is tested without SDL
//! or a controller.

use rollback_net::input::{
    INPUT_ATTACK, INPUT_DOWN, INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT, INPUT_UP,
};

/// How far the left stick must move (of ±32767) to count as a direction.
/// About 37%: far enough that a resting stick never registers.
pub const STICK_THRESHOLD: i16 = 12_000;

/// The parts of a gamepad's state that the game reads.
///
/// Stick axes use SDL's convention: `-32768..=32767`, with **negative Y up**.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PadState {
    pub dpad_up: bool,
    pub dpad_down: bool,
    pub dpad_left: bool,
    pub dpad_right: bool,
    /// Bottom face button (A on Xbox, Cross on PlayStation, B on Nintendo).
    pub south: bool,
    /// Left face button (X on Xbox, Square on PlayStation, Y on Nintendo).
    pub west: bool,
    pub left_x: i16,
    pub left_y: i16,
}

/// The input bits for one gamepad: D-pad or left stick for directions,
/// south face button for `INPUT_JUMP`, west face button for `INPUT_ATTACK`.
pub fn pad_bits(s: &PadState) -> u8 {
    let mut bits = 0;
    if s.dpad_up || s.left_y < -STICK_THRESHOLD {
        bits |= INPUT_UP;
    }
    if s.dpad_down || s.left_y > STICK_THRESHOLD {
        bits |= INPUT_DOWN;
    }
    if s.dpad_left || s.left_x < -STICK_THRESHOLD {
        bits |= INPUT_LEFT;
    }
    if s.dpad_right || s.left_x > STICK_THRESHOLD {
        bits |= INPUT_RIGHT;
    }
    if s.south {
        bits |= INPUT_JUMP;
    }
    if s.west {
        bits |= INPUT_ATTACK;
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resting_pad_is_no_input() {
        let s = PadState {
            left_x: 3000,
            left_y: -3000,
            ..Default::default()
        };
        assert_eq!(pad_bits(&s), 0);
    }

    #[test]
    fn stick_up_is_negative_y() {
        let s = PadState {
            left_y: -32768,
            ..Default::default()
        };
        assert_eq!(pad_bits(&s), INPUT_UP);
        let s = PadState {
            left_y: 32767,
            ..Default::default()
        };
        assert_eq!(pad_bits(&s), INPUT_DOWN);
    }

    #[test]
    fn diagonal_stick_sets_two_bits() {
        let s = PadState {
            left_x: 20_000,
            left_y: -20_000,
            ..Default::default()
        };
        assert_eq!(pad_bits(&s), INPUT_UP | INPUT_RIGHT);
    }

    #[test]
    fn dpad_and_face_buttons() {
        let s = PadState {
            dpad_left: true,
            south: true,
            ..Default::default()
        };
        assert_eq!(pad_bits(&s), INPUT_LEFT | INPUT_JUMP);
        let s = PadState {
            west: true,
            ..Default::default()
        };
        assert_eq!(pad_bits(&s), INPUT_ATTACK);
    }
}
