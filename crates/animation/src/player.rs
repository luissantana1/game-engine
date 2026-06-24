//! Per-instance animation playback state.
//!
//! See `specs/005-animation-system/contracts/animation-system-interface.md`
//! section 2.1 for the full API. Phase 4 will add the `play` and
//! `transition_to` methods (lives in `Animator`, not this struct).

use cgmath::Matrix4;

use super::animation::Animation;

/// Per-instance animation playback state.
///
/// `time` is the current playback time in seconds. `looping` controls
/// whether playback wraps to `0.0` after reaching [`Animation::duration`]
/// (or stays clamped at the last keyframe).
///
/// Used by [`crate::Animation::evaluate`]. Phase 4 will wrap an
/// `Animator` around this to drive the `Transform` component.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimationPlayer {
    pub time: f32,
    pub looping: bool,
}

impl Default for AnimationPlayer {
    fn default() -> Self {
        Self {
            time: 0.0,
            looping: true,
        }
    }
}

impl AnimationPlayer {
    /// Create a new player at `time = 0.0` with `looping = true`.
    #[inline]
    pub const fn new() -> Self {
        Self {
            time: 0.0,
            looping: true,
        }
    }

    /// Advance playback by `dt` seconds. Returns the model matrix
    /// produced by the animation at the new time.
    ///
    /// Behavior:
    /// - If `looping == true` and `animation.duration > 0`, wraps
    ///   `self.time` to `[0, duration)` so the player can run forever.
    /// - If `looping == false`, `self.time` is allowed to exceed
    ///   `duration`; [`Animation::evaluate`] will clamp internally
    ///   so the entity stays at the last keyframe.
    /// - If `animation.duration <= 0.0`, `evaluate` returns the
    ///   identity matrix.
    pub fn step(&mut self, dt: f32, animation: &Animation) -> Matrix4<f32> {
        self.time += dt;
        let t = if self.looping && animation.duration > 0.0 {
            wrap_time(self.time, animation.duration)
        } else {
            self.time
        };
        animation.evaluate(t)
    }
}

/// Wrap `time` to the range `[0, duration)`. For `duration <= 0.0`,
/// returns `time` unchanged (animation will return identity).
#[inline]
fn wrap_time(time: f32, duration: f32) -> f32 {
    if duration <= 0.0 {
        time
    } else {
        let m = time.rem_euclid(duration);
        if m.is_nan() {
            0.0
        } else {
            m
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wrap_time_within_range() {
        assert_eq!(wrap_time(0.5, 2.0), 0.5);
        assert_eq!(wrap_time(1.999, 2.0), 1.999);
    }

    #[test]
    fn test_wrap_time_at_exact_duration() {
        assert_eq!(wrap_time(2.0, 2.0), 0.0);
    }

    #[test]
    fn test_wrap_time_beyond_duration() {
        assert_eq!(wrap_time(5.0, 2.0), 1.0);
        assert_eq!(wrap_time(4.5, 2.0), 0.5);
    }

    #[test]
    fn test_wrap_time_negative() {
        assert_eq!(wrap_time(-0.5, 2.0), 1.5);
    }

    #[test]
    fn test_wrap_time_zero_duration() {
        assert_eq!(wrap_time(5.0, 0.0), 5.0);
    }
}
