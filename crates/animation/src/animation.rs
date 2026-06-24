//! [`Animation`]: an asset that holds keyframe tracks for position,
//! rotation (Phase 2) and scale, plus the `evaluate` function that
//! returns the model matrix at a given time.
//!
//! See `specs/005-animation-system/contracts/animation-system-interface.md`
//! section 2.1 for the full API.

use cgmath::{Matrix4, Quaternion, SquareMatrix, Vector3};

use crate::keyframe::Keyframe;
use crate::lerp;

/// Quaternion rotation keyframe (full implementation lands in Phase 2).
/// Defined here so the rest of Phase 1 can be type-checked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotKeyframe {
    pub time: f32,
    pub value: Quaternion<f32>,
}

/// Animation asset: keyframe tracks for position, rotation, and scale.
///
/// `duration` is the animation length in seconds. `evaluate` clamps
/// the input `time` to `[0.0, duration]`, then linearly interpolates
/// between the two keyframes that bracket `time` on each track.
///
/// To wrap (loop), the caller (e.g., `AnimationPlayer::step`) should
/// reduce `time` to the `[0, duration)` range before calling `evaluate`.
///
/// Empty animations (no keyframes on any track, or `duration <= 0.0`)
/// evaluate to the identity matrix. Tracks with no keyframes use
/// sensible defaults: position `(0, 0, 0)`, scale `(1, 1, 1)`.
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

    /// Sample the position track at `time`. Returns the default
    /// `(0, 0, 0)` if the track is empty.
    pub fn sample_position(&self, time: f32) -> Vector3<f32> {
        sample_vec3(&self.position_keys, time, Vector3::new(0.0, 0.0, 0.0))
    }

    /// Sample the scale track at `time`. Returns the default
    /// `(1, 1, 1)` if the track is empty.
    pub fn sample_scale(&self, time: f32) -> Vector3<f32> {
        sample_vec3(&self.scale_keys, time, Vector3::new(1.0, 1.0, 1.0))
    }

    /// Evaluate the animation at `time` and return the model matrix.
    ///
    /// Behavior:
    /// - If `duration <= 0.0`, returns the identity matrix.
    /// - If `time` is outside `[0, duration]`, it is clamped to that
    ///   range (so the entity stays at the first/last keyframe).
    ///   For looping, reduce `time` to `[0, duration)` before calling.
    /// - If a track has no keyframes, a sensible default is used
    ///   (position = (0,0,0), scale = (1,1,1), rotation = identity).
    /// - Rotation track is currently ignored; Phase 2 adds quaternion
    ///   sampling.
    pub fn evaluate(&self, time: f32) -> Matrix4<f32> {
        if self.duration <= 0.0 {
            return Matrix4::identity();
        }
        let t = time.clamp(0.0, self.duration);

        let position = self.sample_position(t);
        let scale = self.sample_scale(t);
        // Phase 2: sample rotation from rotation_keys (currently identity).
        // Quaternion::new(w, x, y, z). Identity is w=1, xyz=0.
        let rotation = Quaternion::new(1.0, 0.0, 0.0, 0.0);

        let translation = Matrix4::from_translation(position);
        let s = Matrix4::from_nonuniform_scale(scale.x, scale.y, scale.z);
        let r: Matrix4<f32> = rotation.into();

        translation * r * s
    }
}

/// Sample a vec3 keyframe track at time `t`, returning `default`
/// if the track is empty.
///
/// Behavior:
/// - Empty: `default`
/// - Single keyframe: that keyframe's value
/// - `t` before first keyframe: first keyframe's value
/// - `t` after last keyframe: last keyframe's value
/// - Otherwise: linear interpolation between the two bracketing keyframes
fn sample_vec3(keys: &[Keyframe], t: f32, default: Vector3<f32>) -> Vector3<f32> {
    if keys.is_empty() {
        return default;
    }
    if keys.len() == 1 {
        return keys[0].value;
    }
    if t <= keys[0].time {
        return keys[0].value;
    }
    let last = &keys[keys.len() - 1];
    if t >= last.time {
        return last.value;
    }
    for window in keys.windows(2) {
        let a = &window[0];
        let b = &window[1];
        if t >= a.time && t <= b.time {
            let span = b.time - a.time;
            if span <= 0.0 {
                return a.value;
            }
            let local_t = (t - a.time) / span;
            return lerp(a.value, b.value, local_t);
        }
    }
    default
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Zero;

    #[test]
    fn test_sample_vec3_empty_returns_default() {
        let v = sample_vec3(&[], 0.5, Vector3::new(1.0, 2.0, 3.0));
        assert_eq!(v, Vector3::new(1.0, 2.0, 3.0));
    }

    #[test]
    fn test_sample_vec3_single_keyframe() {
        let keys = vec![Keyframe::new(0.0, Vector3::new(7.0, 0.0, 0.0))];
        assert_eq!(sample_vec3(&keys, 0.0, Vector3::zero()), Vector3::new(7.0, 0.0, 0.0));
        assert_eq!(sample_vec3(&keys, 100.0, Vector3::zero()), Vector3::new(7.0, 0.0, 0.0));
    }

    #[test]
    fn test_sample_vec3_clamps_at_edges() {
        let keys = vec![
            Keyframe::new(0.0, Vector3::new(1.0, 0.0, 0.0)),
            Keyframe::new(2.0, Vector3::new(5.0, 0.0, 0.0)),
        ];
        assert_eq!(sample_vec3(&keys, -10.0, Vector3::zero()), Vector3::new(1.0, 0.0, 0.0));
        assert_eq!(sample_vec3(&keys, 100.0, Vector3::zero()), Vector3::new(5.0, 0.0, 0.0));
    }

    #[test]
    fn test_sample_vec3_lerp_midpoint() {
        let keys = vec![
            Keyframe::new(0.0, Vector3::new(0.0, 0.0, 0.0)),
            Keyframe::new(2.0, Vector3::new(4.0, 6.0, 8.0)),
        ];
        let mid = sample_vec3(&keys, 1.0, Vector3::zero());
        assert_eq!(mid, Vector3::new(2.0, 3.0, 4.0));
    }
}
