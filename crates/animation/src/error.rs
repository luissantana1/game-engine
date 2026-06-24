use thiserror::Error;

use crate::skeletal::MAX_BONES;

/// Errors produced by the animation system.
///
/// Variants are added as the corresponding phases land:
/// - `ZeroDuration` (Phase 1: animation has no duration)
/// - `BoneIndexOutOfRange` (Phase 5: bone index exceeds mesh bone count)
/// - `NoBonesUploaded` (Phase 5: skeletal mesh has no bone matrices)
/// - `TooManyBones` (Phase 5: skeletal mesh exceeds the per-mesh cap)
#[derive(Debug, Error)]
pub enum AnimationError {
    /// The animation has no keyframes or a zero duration and cannot
    /// be evaluated to a meaningful model matrix.
    #[error("animation has zero duration; cannot evaluate")]
    ZeroDuration,

    /// Bone index in the input array is out of range for the
    /// skeletal mesh's bone count. The first argument is the
    /// provided index, the second is the mesh's bone count.
    #[error("bone index {0} out of range (max {1}, cap is {MAX_BONES})")]
    BoneIndexOutOfRange(u32, u32),

    /// Skeletal mesh has no bone matrices uploaded.
    #[error("skeletal mesh has no bone matrices uploaded")]
    NoBonesUploaded,

    /// Skeletal mesh has more bones than the per-mesh cap
    /// (`MAX_BONES = 256`).
    #[error("skeletal mesh has {0} bones; cap is {MAX_BONES}")]
    TooManyBones(u32),
}
