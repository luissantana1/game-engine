//! [`Animation`]: an asset that holds keyframe tracks for position,
//! rotation (Phase 2) and scale, plus the `evaluate` function that
//! returns the model matrix at a given time.
//!
//! See `specs/005-animation-system/contracts/animation-system-interface.md`
//! section 2.1 for the full API.

use cgmath::{Matrix4, Quaternion, SquareMatrix, Vector3};

use crate::keyframe::Keyframe;

/// Quaternion rotation keyframe (added in Phase 2). Defined here as
/// a placeholder so the rest of Phase 1 can be type-checked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotKeyframe {
    pub time: f32,
    pub value: Quaternion<f32>,
}

/// Animation asset: keyframe tracks for position, rotation, and scale.
///
/// `duration` is the animation length in seconds. `evaluate` clamps
/// (or wraps) the input `time` based on the `AnimationPlayer::looping`
/// flag, then linearly interpolates between the two keyframes that
/// bracket `time` on each track.
///
/// Empty animations (no keyframes on any track, or `duration == 0.0`)
/// evaluate to the identity matrix.
#[derive(Debug, Clone, Default)]
pub struct Animation {
    pub position_keys: Vec<Keyframe>,
    pub rotation_keys: Vec<RotKeyframe>,
    pub scale_keys: Vec<Keyframe>,
    pub duration: f32,
}

impl Animation {
    /// Create a new empty animation with the given duration.
    #[inline]
    pub const fn new(duration: f32) -> Self {
        Self {
            position_keys: Vec::new(),
            rotation_keys: Vec::new(),
            scale_keys: Vec::new(),
            duration,
        }
    }

    /// Add a position keyframe.
    pub fn add_position_key(&mut self, time: f32, value: Vector3<f32>) {
        self.position_keys.push(Keyframe::new(time, value));
    }

    /// Add a scale keyframe.
    pub fn add_scale_key(&mut self, time: f32, value: Vector3<f32>) {
        self.scale_keys.push(Keyframe::new(time, value));
    }

    /// Add a rotation keyframe.
    pub fn add_rotation_key(&mut self, time: f32, value: Quaternion<f32>) {
        self.rotation_keys.push(RotKeyframe { time, value });
    }

    /// True if the animation has at least one keyframe on any track.
    pub fn is_empty(&self) -> bool {
        self.position_keys.is_empty() && self.rotation_keys.is_empty() && self.scale_keys.is_empty()
    }

    /// Evaluate the animation at `time` and return the model matrix.
    ///
    /// **Stub**: full implementation lands in Phase 1.2. Currently
    /// returns the identity matrix for any input.
    pub fn evaluate(&self, time: f32) -> Matrix4<f32> {
        let _ = time;
        if self.is_empty() || self.duration <= 0.0 {
            return Matrix4::identity();
        }
        Matrix4::identity()
    }
}
