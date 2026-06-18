pub const INPUT_UP: u8 = 1 << 0;
pub const INPUT_DOWN: u8 = 1 << 1;
pub const INPUT_LEFT: u8 = 1 << 2;
pub const INPUT_RIGHT: u8 = 1 << 3;
pub const INPUT_FIRE: u8 = 1 << 4;

pub fn direction(input: u8) -> (f32, f32) {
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

pub fn fire(input: u8) -> bool {
    input & INPUT_FIRE != 0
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
    fn test_fire_bit() {
        assert_eq!(INPUT_FIRE, 0x10);
    }

    #[test]
    fn test_bits_are_distinct() {
        let all = INPUT_UP | INPUT_DOWN | INPUT_LEFT | INPUT_RIGHT | INPUT_FIRE;
        assert_eq!(all, 0x1F);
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
    fn test_fire_true() {
        assert!(fire(INPUT_FIRE));
    }

    #[test]
    fn test_fire_false() {
        assert!(!fire(INPUT_UP));
        assert!(!fire(0));
    }

    #[test]
    fn test_fire_with_other_bits() {
        assert!(fire(INPUT_FIRE | INPUT_UP | INPUT_RIGHT));
    }
}
