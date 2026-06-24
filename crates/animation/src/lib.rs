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
pub mod error;
pub mod keyframe;
pub mod player;

pub use animation::Animation;
pub use error::AnimationError;
pub use keyframe::Keyframe;
pub use player::AnimationPlayer;

/// Linear interpolation between two `Vector3<f32>` values.
///
/// Defined here (re-exported in the [`animation`] module) so it is
/// available to other modules without circular dependencies.
#[inline]
pub fn lerp_vec3(a: cgmath::Vector3<f32>, b: cgmath::Vector3<f32>, t: f32) -> cgmath::Vector3<f32> {
    a + (b - a) * t
}
