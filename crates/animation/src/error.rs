use thiserror::Error;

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
}
