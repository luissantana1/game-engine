//! Input bits: one `u32` per player per frame (`PlayerInput::buttons`).
//! Only the low 9 bits are used so far.

pub const INPUT_UP: u16 = 1 << 0;
pub const INPUT_DOWN: u16 = 1 << 1;
pub const INPUT_LEFT: u16 = 1 << 2;
pub const INPUT_RIGHT: u16 = 1 << 3;
pub const INPUT_ATTACK: u16 = 1 << 4;
pub const INPUT_JUMP: u16 = 1 << 5;
/// Walk modifier: held with left/right, the fighter walks instead of
/// running (like a light stick tilt). Keyboard: Left Shift (player 1),
/// `/` (player 2); gamepad: light stick tilt or the left shoulder.
pub const INPUT_WALK: u16 = 1 << 6;
/// Down was **flicked**, not slowly pushed: set with [`INPUT_DOWN`] while
/// the stick stays down after a quick flick, as Melee requires for a fast
/// fall. Keys and the D-pad are digital, so they always flick.
pub const INPUT_DOWN_FLICK: u16 = 1 << 7;

/// Held: shield on the ground. Pressed in the air: air dodge.
pub const INPUT_SHIELD: u16 = 1 << 8;

/// Old name of [`INPUT_ATTACK`].
#[deprecated(note = "use INPUT_ATTACK")]
pub const INPUT_FIRE: u16 = INPUT_ATTACK;

/// Buttons pressed this frame that were up last frame (the press edge).
/// Jump and attack trigger on the press, so holding a button doesn't
/// repeat them (spec 007, D9).
///
/// ```
/// use rollback_net::input::{INPUT_JUMP, pressed};
/// let held = INPUT_JUMP as u32;
/// assert_eq!(pressed(held, 0) & held, held); // just pressed
/// assert_eq!(pressed(held, held), 0); // still held: no new press
/// ```
pub fn pressed(buttons: u32, prev: u32) -> u32 {
    buttons & !prev
}

pub fn direction(input: u16) -> (f32, f32) {
    let mut dx = 0.0f32;
    let mut dy = 0.0f32;
    if input & INPUT_UP != 0 {
        dy += 1.0;
    }
    if input & INPUT_DOWN != 0 {
        dy -= 1.0;
    }
    if input & INPUT_LEFT != 0 {
        dx -= 1.0;
    }
    if input & INPUT_RIGHT != 0 {
        dx += 1.0;
    }
    let len = (dx * dx + dy * dy).sqrt();
    if len > 0.0 {
        (dx / len, dy / len)
    } else {
        (0.0, 0.0)
    }
}

pub fn attack(input: u16) -> bool {
    input & INPUT_ATTACK != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_up_bit() {
        assert_eq!(INPUT_UP, 0x01);
    }

    #[test]
    fn test_down_bit() {
        assert_eq!(INPUT_DOWN, 0x02);
    }

    #[test]
    fn test_left_bit() {
        assert_eq!(INPUT_LEFT, 0x04);
    }

    #[test]
    fn test_right_bit() {
        assert_eq!(INPUT_RIGHT, 0x08);
    }

    #[test]
    fn test_attack_and_jump_bits() {
        assert_eq!(INPUT_ATTACK, 0x10);
        assert_eq!(INPUT_JUMP, 0x20);
        #[allow(deprecated)]
        let old = INPUT_FIRE;
        assert_eq!(old, INPUT_ATTACK);
    }

    #[test]
    fn test_bits_are_distinct() {
        let all = INPUT_UP
            | INPUT_DOWN
            | INPUT_LEFT
            | INPUT_RIGHT
            | INPUT_ATTACK
            | INPUT_JUMP
            | INPUT_WALK
            | INPUT_DOWN_FLICK
            | INPUT_SHIELD;
        assert_eq!(all, 0x1FF);
    }

    #[test]
    fn test_pressed_is_the_press_edge() {
        let (jump, attack) = (INPUT_JUMP as u32, INPUT_ATTACK as u32);
        assert_eq!(pressed(jump, 0), jump);
        assert_eq!(pressed(jump, jump), 0);
        assert_eq!(pressed(0, jump), 0, "release is not a press");
        assert_eq!(pressed(jump | attack, jump), attack);
    }

    #[test]
    fn test_direction_up() {
        let (dx, dy) = direction(INPUT_UP);
        assert!((dx - 0.0).abs() < 1e-6);
        assert!((dy - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_direction_down() {
        let (dx, dy) = direction(INPUT_DOWN);
        assert!((dx - 0.0).abs() < 1e-6);
        assert!((dy - (-1.0)).abs() < 1e-6);
    }

    #[test]
    fn test_direction_left() {
        let (dx, dy) = direction(INPUT_LEFT);
        assert!((dx - (-1.0)).abs() < 1e-6);
        assert!((dy - 0.0).abs() < 1e-6);
    }

    #[test]
    fn test_direction_right() {
        let (dx, dy) = direction(INPUT_RIGHT);
        assert!((dx - 1.0).abs() < 1e-6);
        assert!((dy - 0.0).abs() < 1e-6);
    }

    #[test]
    fn test_direction_up_right() {
        let (dx, dy) = direction(INPUT_UP | INPUT_RIGHT);
        assert!((dx - 0.70710677).abs() < 1e-6);
        assert!((dy - 0.70710677).abs() < 1e-6);
    }

    #[test]
    fn test_direction_zero() {
        let (dx, dy) = direction(0);
        assert!((dx - 0.0).abs() < 1e-6);
        assert!((dy - 0.0).abs() < 1e-6);
    }

    #[test]
    fn test_attack_true() {
        assert!(attack(INPUT_ATTACK));
    }

    #[test]
    fn test_attack_false() {
        assert!(!attack(INPUT_UP));
        assert!(!attack(0));
    }

    #[test]
    fn test_attack_with_other_bits() {
        assert!(attack(INPUT_ATTACK | INPUT_UP | INPUT_RIGHT));
    }
}
