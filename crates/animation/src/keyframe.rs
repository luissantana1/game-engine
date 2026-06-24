//! Keyframe types for vector-valued animation tracks (position, scale).

use cgmath::Vector3;

/// Single keyframe for a `Vector3<f32>` animation track.
///
/// `time` is the time in seconds at which the keyframe's `value` is
/// reached. `value` is the interpolated value at `time` (or the
/// clamped value past the last keyframe).
///
/// Used for both the `position_keys` and `scale_keys` tracks of
/// [`crate::Animation`]. Quaternion rotation tracks use the separate
/// `RotKeyframe` type (added in Phase 2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keyframe {
    pub time: f32,
    pub value: Vector3<f32>,
}

impl Keyframe {
    /// Create a new keyframe with the given time and value.
    #[inline]
    pub const fn new(time: f32, value: Vector3<f32>) -> Self {
        Self { time, value }
    }
}

impl Default for Keyframe {
    fn default() -> Self {
        Self {
            time: 0.0,
            value: Vector3::new(0.0, 0.0, 0.0),
        }
    }
}
