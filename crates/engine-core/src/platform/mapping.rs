//! Gamepad state -> rollback input bits. Pure, so it is tested without SDL
//! or a controller.

use rollback_net::input::{
    INPUT_ATTACK, INPUT_DOWN, INPUT_DOWN_FLICK, INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT, INPUT_SHIELD,
    INPUT_UP, INPUT_WALK,
};

/// How far the left stick must move (of ±32767) to count as a direction.
/// About 37%: far enough that a resting stick never registers.
pub const STICK_THRESHOLD: i16 = 12_000;

/// Left or right past [`STICK_THRESHOLD`] with the stick pushed no further
/// than this overall (about 73%) is a light tilt: the fighter walks
/// (`INPUT_WALK`). Further, or any full diagonal, runs.
pub const RUN_THRESHOLD: i16 = 24_000;

/// How far a trigger must be pulled (of 32767) to shield: about a third.
pub const TRIGGER_THRESHOLD: i16 = 11_000;

/// How far down the stick must reach (about 73%) for a flick.
pub const FLICK_DEPTH: i16 = 24_000;

/// A flick reaches [`FLICK_DEPTH`] within this long of leaving the centre
/// (passing [`STICK_THRESHOLD`]): about four frames at 60 Hz. Slower is a
/// push, which still counts as down but not as a flick.
pub const FLICK_WINDOW_MS: u64 = 66;

/// Tells a quick downward flick of the stick from a slow push (Melee's
/// fast fall needs a flick). Update it once per poll with the stick's Y and
/// the time; it stays flicked while the stick stays down.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DownFlick {
    left_centre_ms: Option<u64>,
    flicked: bool,
}

impl DownFlick {
    /// `y` is SDL's left-stick Y (positive is down); `now_ms` any clock in
    /// milliseconds. Returns whether the stick is down after a flick.
    pub fn update(&mut self, y: i16, now_ms: u64) -> bool {
        if y <= STICK_THRESHOLD {
            *self = DownFlick::default();
            return false;
        }
        let start = *self.left_centre_ms.get_or_insert(now_ms);
        if y >= FLICK_DEPTH && now_ms.saturating_sub(start) <= FLICK_WINDOW_MS {
            self.flicked = true;
        }
        self.flicked
    }

    pub fn flicked(&self) -> bool {
        self.flicked
    }
}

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
    /// Left shoulder: walk modifier, for walking with the D-pad.
    pub left_shoulder: bool,
    /// Right shoulder: shield, like the triggers.
    pub right_shoulder: bool,
    /// The further pulled trigger, `0..=32767`.
    pub trigger: i16,
    pub left_x: i16,
    pub left_y: i16,
    /// The stick was flicked down (from [`DownFlick`]).
    pub stick_flicked_down: bool,
}

/// The input bits for one gamepad: D-pad or left stick for directions,
/// south face button for `INPUT_JUMP`, west face button for `INPUT_ATTACK`,
/// right shoulder or either trigger for `INPUT_SHIELD`.
/// A light horizontal stick tilt, or the left shoulder, adds `INPUT_WALK`.
pub fn pad_bits(s: &PadState) -> u16 {
    let mut bits = 0;
    if s.dpad_up || s.left_y < -STICK_THRESHOLD {
        bits |= INPUT_UP;
    }
    if s.dpad_down || s.left_y > STICK_THRESHOLD {
        bits |= INPUT_DOWN;
    }
    // The D-pad is digital: always a flick. The stick only after a quick
    // flick.
    if s.dpad_down || (s.stick_flicked_down && s.left_y > STICK_THRESHOLD) {
        bits |= INPUT_DOWN_FLICK;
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
    if s.right_shoulder || s.trigger > TRIGGER_THRESHOLD {
        bits |= INPUT_SHIELD;
    }
    // Light tilt: pointing left or right, but the whole stick (not just X)
    // pushed no further than RUN_THRESHOLD, so a full diagonal still runs.
    let (x, y) = (s.left_x as i64, s.left_y as i64);
    let pushed_sq = x * x + y * y;
    let run_sq = (RUN_THRESHOLD as i64).pow(2);
    let light_tilt = x.abs() > STICK_THRESHOLD as i64 && pushed_sq <= run_sq;
    if s.left_shoulder || (light_tilt && !s.dpad_left && !s.dpad_right) {
        bits |= INPUT_WALK;
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_flick_down_is_a_flick_and_a_slow_push_is_not() {
        let mut f = DownFlick::default();
        // Centre, then all the way down one poll later.
        assert!(!f.update(0, 0));
        assert!(f.update(32_000, 16));
        assert!(f.update(20_000, 400), "stays flicked while held down");
        assert!(!f.update(5_000, 416), "back to the centre resets it");

        // Slow: passes the threshold, reaches the depth 200 ms later.
        let mut f = DownFlick::default();
        for (y, t) in [(0, 0), (13_000, 16), (18_000, 100), (30_000, 216)] {
            assert!(!f.update(y, t), "y {y} at {t} ms");
        }
        // Just inside the window still counts.
        let mut f = DownFlick::default();
        f.update(13_000, 0);
        assert!(f.update(FLICK_DEPTH, FLICK_WINDOW_MS));
    }

    #[test]
    fn right_shoulder_and_triggers_shield() {
        let shoulder = PadState {
            right_shoulder: true,
            ..Default::default()
        };
        assert_eq!(pad_bits(&shoulder), INPUT_SHIELD);
        for (trigger, bits) in [(32_767, INPUT_SHIELD), (3_000, 0)] {
            let s = PadState {
                trigger,
                ..Default::default()
            };
            assert_eq!(pad_bits(&s), bits);
        }
    }

    #[test]
    fn down_bits_from_stick_and_dpad() {
        let both = INPUT_DOWN | INPUT_DOWN_FLICK;
        let pushed = PadState {
            left_y: 30_000,
            ..Default::default()
        };
        assert_eq!(pad_bits(&pushed), INPUT_DOWN, "a push is down, not a flick");
        let flicked = PadState {
            stick_flicked_down: true,
            ..pushed
        };
        assert_eq!(pad_bits(&flicked), both);
        let dpad = PadState {
            dpad_down: true,
            ..Default::default()
        };
        assert_eq!(pad_bits(&dpad), both);
    }

    #[test]
    fn light_tilt_walks_and_full_tilt_runs() {
        let tilt = |x| PadState {
            left_x: x,
            ..Default::default()
        };
        assert_eq!(pad_bits(&tilt(18_000)), INPUT_RIGHT | INPUT_WALK);
        assert_eq!(pad_bits(&tilt(-18_000)), INPUT_LEFT | INPUT_WALK);
        assert_eq!(pad_bits(&tilt(32_767)), INPUT_RIGHT);
        assert_eq!(pad_bits(&tilt(-32_768)), INPUT_LEFT);
        assert_eq!(pad_bits(&tilt(RUN_THRESHOLD)), INPUT_RIGHT | INPUT_WALK);
        assert_eq!(pad_bits(&tilt(RUN_THRESHOLD + 1)), INPUT_RIGHT);
    }

    #[test]
    fn shoulder_is_the_walk_modifier_for_the_dpad() {
        let s = PadState {
            dpad_right: true,
            ..Default::default()
        };
        assert_eq!(pad_bits(&s), INPUT_RIGHT, "D-pad alone runs");
        let s = PadState {
            dpad_right: true,
            left_shoulder: true,
            ..Default::default()
        };
        assert_eq!(pad_bits(&s), INPUT_RIGHT | INPUT_WALK);
    }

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
