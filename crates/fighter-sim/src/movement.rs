//! Walking, air control, jumping, gravity and facing.

use rollback_net::input::{INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT};

use crate::defaults::CharacterDef;
use crate::fx::Fx;
use crate::math::Facing;
use crate::state::Fighter;

/// −1, 0 or +1 from the left/right buttons (both held = 0).
pub fn horizontal(buttons: u32) -> i32 {
    let left = buttons & INPUT_LEFT as u32 != 0;
    let right = buttons & INPUT_RIGHT as u32 != 0;
    right as i32 - left as i32
}

/// Move `value` toward `target` by at most `step`.
fn approach(value: Fx, target: Fx, step: Fx) -> Fx {
    if value < target {
        (value + step).min(target)
    } else {
        (value - step).max(target)
    }
}

/// One frame of movement for `f`. `pressed` holds the buttons pressed this
/// frame (not held from the last one). Ends by moving the fighter by its
/// velocity; stage collision runs next.
pub fn apply(f: &mut Fighter, buttons: u32, pressed: u32, c: &CharacterDef) {
    let dir = horizontal(buttons);

    if f.grounded {
        // N64 snappy: full walk speed at once, stop at once.
        f.velocity.x = c.walk_speed * dir;
        match dir {
            1 => f.facing = Facing::Right,
            -1 => f.facing = Facing::Left,
            _ => {}
        }
    } else if dir != 0 {
        // Air control: steer toward top air speed; no input keeps momentum.
        // Facing doesn't change in the air.
        f.velocity.x = approach(f.velocity.x, c.air_speed * dir, c.air_accel);
    }

    if pressed & INPUT_JUMP as u32 != 0 {
        if f.grounded {
            f.velocity.y = c.jump_velocity;
            f.grounded = false;
            f.jumps_left = c.max_jumps.saturating_sub(1);
        } else if f.jumps_left > 0 {
            f.velocity.y = c.double_jump_velocity;
            f.jumps_left -= 1;
        }
    }

    if !f.grounded {
        f.velocity.y = (f.velocity.y - c.gravity).max(-c.max_fall_speed);
    }

    f.position += f.velocity;
}
