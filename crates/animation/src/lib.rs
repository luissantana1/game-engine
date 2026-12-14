//! Animation system: keyframe-based transforms, blending, skeletal meshes.
//!
//! This crate implements a CPU-driven animation system that evaluates
//! keyframe-based animations (position, rotation, scale) and returns
//! the resulting transform matrix. See
//! `specs/005-animation-system/plan-animation-system.md` for the
//! implementation roadmap.
//!
//! Phase 1 introduces [`Keyframe`], [`Animation`], [`AnimationPlayer`]
//! and the [`animation::Animation::evaluate`] function. Later phases
//! add quaternion rotation, blending, multi-animation, and (optionally,
//! behind `feature = "skeletal"`) GPU skeletal animation.

#![warn(missing_debug_implementations)]
#![warn(rust_2018_idioms)]
#![warn(unreachable_pub)]

pub mod animation;
pub mod animator;
pub mod error;
pub mod keyframe;
pub mod player;
#[cfg(feature = "skeletal")]
pub mod skeletal;
#[cfg(feature = "skeletal")]
pub mod vulkan;

pub use animation::{Animation, RestPose, RotKeyframe, blend_vec3, slerp};
pub use animator::Animator;
pub use error::AnimationError;
pub use keyframe::Keyframe;
pub use player::AnimationPlayer;
#[cfg(feature = "skeletal")]
pub use skeletal::{MAX_BONES, SkeletalMesh};
#[cfg(feature = "skeletal")]
pub use vulkan::model_matrix_ubo;

/// Linear interpolation between two `Vector3<f32>` values.
///
/// Returns `a + (b - a) * t`. Caller is responsible for clamping
/// `t` to `[0.0, 1.0]` if needed; this function does not clamp.
///
/// See `specs/005-animation-system/contracts/animation-system-interface.md`
/// section 2.1.
#[inline]
pub fn lerp(a: cgmath::Vector3<f32>, b: cgmath::Vector3<f32>, t: f32) -> cgmath::Vector3<f32> {
    a + (b - a) * t
}

/// Saturate `t` to the range `[0.0, 1.0]`.
#[inline]
pub fn saturate(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}
