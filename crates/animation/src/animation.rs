//! [`Animation`]: an asset that holds keyframe tracks for position,
//! rotation (Phase 2) and scale, plus the `evaluate` function that
//! returns the model matrix at a given time.
//!
//! See `specs/005-animation-system/contracts/animation-system-interface.md`
//! section 2.1 + 2.2 for the full API.

use cgmath::{InnerSpace, Matrix3, Matrix4, Quaternion, SquareMatrix, Vector3};

use crate::keyframe::Keyframe;
use crate::lerp;

/// Quaternion rotation keyframe.
///
/// Used for the `rotation_keys` track of [`Animation`]. The
/// quaternion is stored as `Quaternion<f32>` (cgmath's native
/// representation, equivalent to glam's `Quat`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotKeyframe {
    pub time: f32,
    pub value: Quaternion<f32>,
}

impl Default for RotKeyframe {
    fn default() -> Self {
        Self {
            time: 0.0,
            value: Quaternion::new(1.0, 0.0, 0.0, 0.0),
        }
    }
}

/// Spherical linear interpolation between two quaternions.
///
/// Thin wrapper around cgmath's `Quaternion::slerp` so it's
/// discoverable as `animation::slerp`. Caller is responsible for
/// clamping `t` to `[0.0, 1.0]` if needed.
#[inline]
pub fn slerp(a: Quaternion<f32>, b: Quaternion<f32>, t: f32) -> Quaternion<f32> {
    a.slerp(b, t)
}

/// Linear blend between two `Vector3<f32>` values.
///
/// `blend_vec3(a, b, t) = a * (1.0 - t) + b * t`. Mathematically
/// equivalent to [`crate::lerp`] but named for semantic clarity:
/// use `lerp` for interpolating within a single animation track,
/// use `blend_vec3` for combining two animation tracks (e.g.,
/// during a transition). Caller is responsible for clamping `t`
/// to `[0.0, 1.0]` if needed.
#[inline]
pub fn blend_vec3(a: Vector3<f32>, b: Vector3<f32>, t: f32) -> Vector3<f32> {
    a * (1.0 - t) + b * t
}

/// Animation asset: keyframe tracks for position, rotation, and scale.
///
/// `duration` is the animation length in seconds. `evaluate` clamps
/// the input `time` to `[0.0, duration]`, then interpolates between
/// the two keyframes that bracket `time` on each track. Position and
/// scale tracks use linear interpolation; rotation uses slerp.
///
/// To wrap (loop), the caller (e.g., `AnimationPlayer::step`) should
/// reduce `time` to the `[0, duration)` range before calling `evaluate`.
///
/// Empty animations (no keyframes on any track, or `duration <= 0.0`)
/// evaluate to the identity matrix. Tracks with no keyframes use
/// sensible defaults: position `(0, 0, 0)`, scale `(1, 1, 1)`,
/// rotation = identity quaternion.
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

    /// Sample the rotation track at `time` using slerp between
    /// bracketing keyframes. Returns the identity quaternion if
    /// the track is empty.
    pub fn sample_rotation(&self, time: f32) -> Quaternion<f32> {
        sample_quat(
            &self.rotation_keys,
            time,
            Quaternion::new(1.0, 0.0, 0.0, 0.0),
        )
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
    pub fn evaluate(&self, time: f32) -> Matrix4<f32> {
        if self.duration <= 0.0 {
            return Matrix4::identity();
        }
        let t = time.clamp(0.0, self.duration);

        let position = self.sample_position(t);
        let scale = self.sample_scale(t);
        let rotation = self.sample_rotation(t);

        let translation = Matrix4::from_translation(position);
        let s = Matrix4::from_nonuniform_scale(scale.x, scale.y, scale.z);
        let r: Matrix4<f32> = rotation.into();

        translation * r * s
    }

    /// Evaluate at `time`, using `rest` for every channel this animation has
    /// no keys for.
    ///
    /// This follows glTF: a channel that is not animated keeps the node's
    /// rest value, and a track with a single key holds that key at every
    /// time (even though its duration is 0). Use this for skeleton bones;
    /// [`Animation::evaluate`] instead falls back to identity, which collapses
    /// bones that only animate rotation onto their parent.
    pub fn evaluate_with_rest(&self, time: f32, rest: &RestPose) -> Matrix4<f32> {
        self.sample_pose(time, rest).to_matrix()
    }

    /// Like [`Animation::evaluate_with_rest`], but as separate translation,
    /// rotation and scale, which can be blended with another pose.
    pub fn sample_pose(&self, time: f32, rest: &RestPose) -> RestPose {
        let t = time.clamp(0.0, self.duration.max(0.0));
        RestPose {
            translation: sample_vec3(&self.position_keys, t, rest.translation),
            rotation: sample_quat(&self.rotation_keys, t, rest.rotation),
            scale: sample_vec3(&self.scale_keys, t, rest.scale),
        }
    }

    /// Evaluate only the rotation at `time` (no translation, no scale).
    /// Returns a pure rotation matrix. Used by the skeletal animation
    /// system when the bone's translation is handled by the IBM.
    pub fn evaluate_rotation_only(&self, time: f32) -> Matrix4<f32> {
        if self.duration <= 0.0 {
            return Matrix4::identity();
        }
        let t = time.clamp(0.0, self.duration);
        let rotation = self.sample_rotation(t);
        let r: Matrix4<f32> = rotation.into();
        r
    }
}

/// A bone's rest (bind) pose split into translation, rotation and scale,
/// used as the fallback for channels an animation does not drive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RestPose {
    pub translation: Vector3<f32>,
    pub rotation: Quaternion<f32>,
    pub scale: Vector3<f32>,
}

impl Default for RestPose {
    fn default() -> Self {
        Self {
            translation: Vector3::new(0.0, 0.0, 0.0),
            rotation: Quaternion::new(1.0, 0.0, 0.0, 0.0),
            scale: Vector3::new(1.0, 1.0, 1.0),
        }
    }
}

impl RestPose {
    pub fn to_matrix(&self) -> Matrix4<f32> {
        Matrix4::from_translation(self.translation)
            * Matrix4::from(self.rotation)
            * Matrix4::from_nonuniform_scale(self.scale.x, self.scale.y, self.scale.z)
    }

    /// Part of the way from `self` (0) to `to` (1). Rotations take the
    /// short way round.
    pub fn blend(&self, to: &RestPose, t: f32) -> RestPose {
        RestPose {
            translation: self.translation + (to.translation - self.translation) * t,
            rotation: slerp(self.rotation, to.rotation, t),
            scale: self.scale + (to.scale - self.scale) * t,
        }
    }

    /// Decompose a TRS matrix (no shear). A mirrored matrix (negative
    /// determinant) is represented with a negative X scale.
    pub fn from_matrix(m: &Matrix4<f32>) -> Self {
        let translation = m.w.truncate();
        let mut cols = [m.x.truncate(), m.y.truncate(), m.z.truncate()];
        let mut scale = Vector3::new(
            cols[0].magnitude(),
            cols[1].magnitude(),
            cols[2].magnitude(),
        );
        if scale.x <= f32::EPSILON || scale.y <= f32::EPSILON || scale.z <= f32::EPSILON {
            return Self {
                translation,
                ..Self::default()
            };
        }
        if Matrix3::from_cols(cols[0], cols[1], cols[2]).determinant() < 0.0 {
            scale.x = -scale.x;
        }
        cols[0] /= scale.x;
        cols[1] /= scale.y;
        cols[2] /= scale.z;
        let rotation = Quaternion::from(Matrix3::from_cols(cols[0], cols[1], cols[2])).normalize();
        Self {
            translation,
            rotation,
            scale,
        }
    }
}

/// Sample a vec3 keyframe track at time `t`, returning `default`
/// if the track is empty.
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

/// Sample a quaternion keyframe track at time `t` using slerp,
/// returning `default` if the track is empty.
fn sample_quat(keys: &[RotKeyframe], t: f32, default: Quaternion<f32>) -> Quaternion<f32> {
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
            return slerp(a.value, b.value, local_t);
        }
    }
    default
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_mat(a: Matrix4<f32>, b: Matrix4<f32>) -> bool {
        let a: &[f32; 16] = a.as_ref();
        let b: &[f32; 16] = b.as_ref();
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
    }

    fn rest_example() -> (Matrix4<f32>, RestPose) {
        let m = Matrix4::from_translation(Vector3::new(1.0, 2.0, 3.0))
            * Matrix4::from(Quaternion::new(0.9238795, 0.0, 0.3826834, 0.0))
            * Matrix4::from_nonuniform_scale(2.0, 2.0, 2.0);
        (m, RestPose::from_matrix(&m))
    }

    #[test]
    fn rest_pose_round_trips_through_matrix() {
        let (m, rest) = rest_example();
        let rebuilt = Animation::default().evaluate_with_rest(0.0, &rest);
        assert!(approx_mat(m, rebuilt));
    }

    // Regression: bones that animate only rotation (fingers, shoulders in
    // Mixamo rigs) lost their rest translation and collapsed onto the parent.
    #[test]
    fn missing_translation_keeps_rest_value() {
        let (_, rest) = rest_example();
        let mut anim = Animation::default();
        anim.add_rotation_key(0.0, Quaternion::new(1.0, 0.0, 0.0, 0.0));
        anim.add_rotation_key(1.0, Quaternion::new(1.0, 0.0, 0.0, 0.0));
        let m = anim.evaluate_with_rest(0.5, &rest);
        assert!((m.w.x - 1.0).abs() < 1e-5);
        assert!((m.w.y - 2.0).abs() < 1e-5);
        assert!((m.w.z - 3.0).abs() < 1e-5);
    }

    // Regression: single-key tracks have duration 0 and were evaluated as
    // identity, dropping held poses such as a clenched fist.
    #[test]
    fn single_key_track_holds_its_value() {
        let rot = Quaternion::new(
            std::f32::consts::FRAC_1_SQRT_2,
            std::f32::consts::FRAC_1_SQRT_2,
            0.0,
            0.0,
        );
        let mut anim = Animation::default();
        anim.add_rotation_key(0.0, rot);
        assert_eq!(anim.duration, 0.0);
        let m = anim.evaluate_with_rest(1.3, &RestPose::default());
        assert!(approx_mat(m, Matrix4::from(rot)));
    }

    use cgmath::{Deg, Rotation3, Zero};

    #[test]
    fn test_sample_vec3_empty_returns_default() {
        let v = sample_vec3(&[], 0.5, Vector3::new(1.0, 2.0, 3.0));
        assert_eq!(v, Vector3::new(1.0, 2.0, 3.0));
    }

    #[test]
    fn test_sample_vec3_single_keyframe() {
        let keys = vec![Keyframe::new(0.0, Vector3::new(7.0, 0.0, 0.0))];
        assert_eq!(
            sample_vec3(&keys, 0.0, Vector3::zero()),
            Vector3::new(7.0, 0.0, 0.0)
        );
        assert_eq!(
            sample_vec3(&keys, 100.0, Vector3::zero()),
            Vector3::new(7.0, 0.0, 0.0)
        );
    }

    #[test]
    fn test_sample_vec3_clamps_at_edges() {
        let keys = vec![
            Keyframe::new(0.0, Vector3::new(1.0, 0.0, 0.0)),
            Keyframe::new(2.0, Vector3::new(5.0, 0.0, 0.0)),
        ];
        assert_eq!(
            sample_vec3(&keys, -10.0, Vector3::zero()),
            Vector3::new(1.0, 0.0, 0.0)
        );
        assert_eq!(
            sample_vec3(&keys, 100.0, Vector3::zero()),
            Vector3::new(5.0, 0.0, 0.0)
        );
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

    #[test]
    fn test_rot_keyframe_default_is_identity() {
        let k = RotKeyframe::default();
        assert_eq!(k.time, 0.0);
        assert_eq!(k.value, Quaternion::new(1.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn test_slerp_identity_identity_is_identity() {
        let a = Quaternion::new(1.0, 0.0, 0.0, 0.0);
        let b = Quaternion::new(1.0, 0.0, 0.0, 0.0);
        let r = slerp(a, b, 0.5);
        // Identity slerp identity should be identity
        assert!((r.s - 1.0).abs() < 1e-6);
        assert!(r.v.x.abs() < 1e-6);
        assert!(r.v.y.abs() < 1e-6);
        assert!(r.v.z.abs() < 1e-6);
    }

    #[test]
    fn test_slerp_halfway_is_45_degrees() {
        // slerp(identity, 90deg, 0.5) is unambiguous: must be 45deg
        // about the same axis. (slerp from identity to 180deg is
        // ambiguous because both paths are equally short.)
        let id = Quaternion::new(1.0, 0.0, 0.0, 0.0);
        let half = slerp(id, Quaternion::from_angle_z(Deg(90.0)), 0.5);
        let expected = Quaternion::from_angle_z(Deg(45.0));
        let (s, v) = (half.s, half.v);
        let (es, ev) = (expected.s, expected.v);
        assert!((s - es).abs() < 1e-5, "s={} es={}", s, es);
        assert!((v.x - ev.x).abs() < 1e-5, "vx={} evx={}", v.x, ev.x);
        assert!((v.y - ev.y).abs() < 1e-5, "vy={} evy={}", v.y, ev.y);
        assert!((v.z - ev.z).abs() < 1e-5, "vz={} evz={}", v.z, ev.z);
    }

    #[test]
    fn test_slerp_endpoints_preserve_inputs() {
        // slerp(a, b, 0.0) = a, slerp(a, b, 1.0) = b
        let a = Quaternion::from_angle_y(Deg(30.0));
        let b = Quaternion::from_angle_y(Deg(120.0));
        let at_zero = slerp(a, b, 0.0);
        let at_one = slerp(a, b, 1.0);
        let eps = 1e-5;
        assert!((at_zero.s - a.s).abs() < eps);
        assert!((at_one.s - b.s).abs() < eps);
    }

    #[test]
    fn test_sample_quat_clamps_at_edges() {
        let keys = vec![
            RotKeyframe {
                time: 0.0,
                value: Quaternion::new(1.0, 0.0, 0.0, 0.0),
            },
            RotKeyframe {
                time: 2.0,
                value: Quaternion::from_angle_z(Deg(180.0)),
            },
        ];
        let at_start = sample_quat(&keys, -10.0, Quaternion::new(1.0, 0.0, 0.0, 0.0));
        assert_eq!(at_start, Quaternion::new(1.0, 0.0, 0.0, 0.0));
        let at_end = sample_quat(&keys, 100.0, Quaternion::new(1.0, 0.0, 0.0, 0.0));
        assert_eq!(at_end, Quaternion::from_angle_z(Deg(180.0)));
    }

    #[test]
    fn test_blend_vec3_midpoint() {
        let a = Vector3::new(0.0, 0.0, 0.0);
        let b = Vector3::new(2.0, 0.0, 0.0);
        let mid = blend_vec3(a, b, 0.5);
        assert_eq!(mid, Vector3::new(1.0, 0.0, 0.0));
    }

    #[test]
    fn test_blend_vec3_edge_values() {
        let a = Vector3::new(1.0, 2.0, 3.0);
        let b = Vector3::new(7.0, 8.0, 9.0);
        // t=0 returns a
        assert_eq!(blend_vec3(a, b, 0.0), a);
        // t=1 returns b
        assert_eq!(blend_vec3(a, b, 1.0), b);
    }
}
