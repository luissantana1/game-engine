//! Per-instance animation playback state.
//!
//! See `specs/005-animation-system/contracts/animation-system-interface.md`
//! section 2.1 for the full API. Phase 1.2 will add the `update` method
//! that advances playback by a delta-time and returns the resulting
//! model matrix; Phase 4 will add the `play` and `transition_to` methods.

use cgmath::Matrix4;

/// Per-instance animation playback state.
///
/// `time` is the current playback time in seconds. `looping` controls
/// whether playback wraps to `0.0` after reaching [`Animation::duration`]
/// (or stays clamped at the last keyframe).
///
/// Used by [`crate::Animation::evaluate`] and (in Phase 4) by
/// `Animator::update`.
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
    /// **Stub**: full implementation lands in Phase 1.2.
    pub fn step(&mut self, dt: f32, animation: &super::Animation) -> Matrix4<f32> {
        self.time += dt;
        animation.evaluate(self.time)
    }
}
