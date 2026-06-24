//! Skeletal mesh data: bone count, current bone matrices, inverse bind poses.
//!
//! This is Phase 5 of the animation system. Currently the type
//! definition lives in the animation crate (no GPU/renderer
//! dependency). Wiring it into the rend3 renderer + bone SSBO +
//! skinning shader is the rest of A12 in the integration plan
//! (sub-steps 5.3-5.5).
//!
//! See `specs/005-animation-system/contracts/animation-system-interface.md`
//! section 2.5 for the contract.

use cgmath::{Matrix4, SquareMatrix};

use super::animation::Animation;
use super::error::AnimationError;

/// Maximum number of bones per skeletal mesh. Capped at 256 to
/// match Vulkan's minimum `maxStorageBufferRange` of 64 KB minus
/// other per-mesh overhead (256 * 64 bytes = 16 KB).
///
/// Skeletons with more than 256 bones are an error (will be
/// addressed by a future "split draw calls" spec).
pub const MAX_BONES: u32 = 256;

/// Skeletal mesh data: bone count, current bone matrices, inverse bind poses.
///
/// `bone_count` is the number of bones actually used by this mesh
/// (must be `<= MAX_BONES`). `bone_matrices` is the per-bone world
/// transform for the current frame, indexed by bone id. `inverse_bind_poses`
/// is the per-bone inverse world transform from the rest pose, indexed
/// by bone id. The final skinning matrix for a vertex is
/// `bone_matrices[i] * inverse_bind_poses[i]`, weighted by `weights[i]`.
#[derive(Debug, Clone)]
pub struct SkeletalMesh {
    pub bone_count: u32,
    pub bone_matrices: Vec<Matrix4<f32>>,
    pub inverse_bind_poses: Vec<Matrix4<f32>>,
}

impl SkeletalMesh {
    /// Create a new empty skeletal mesh with no bones.
    pub fn new() -> Self {
        Self {
            bone_count: 0,
            bone_matrices: Vec::new(),
            inverse_bind_poses: Vec::new(),
        }
    }

    /// Add a bone with the given inverse bind pose. Bone matrices are
    /// initialized to identity (they're updated by the animation
    /// system each frame).
    ///
    /// Returns `AnimationError::TooManyBones(n)` if adding this bone
    /// would exceed `MAX_BONES`.
    pub fn add_bone(&mut self, inverse_bind_pose: Matrix4<f32>) -> Result<(), AnimationError> {
        if self.bone_count >= MAX_BONES {
            return Err(AnimationError::TooManyBones(self.bone_count + 1));
        }
        self.bone_matrices.push(Matrix4::identity());
        self.inverse_bind_poses.push(inverse_bind_pose);
        self.bone_count += 1;
        Ok(())
    }

    /// Evaluate the world-space bone matrices from per-bone animation
    /// times. `animations[i]` is the animation driving bone `i`,
    /// `times[i]` is the playback time for bone `i`.
    ///
    /// Returns `AnimationError::BoneIndexOutOfRange(idx, bone_count)` if
    /// the bone count and the input length don't match. Returns
    /// `AnimationError::TooManyBones(n)` if the input exceeds MAX_BONES.
    pub fn evaluate_bone_transforms(
        &self,
        animations: &[&Animation],
        times: &[f32],
    ) -> Result<Vec<Matrix4<f32>>, AnimationError> {
        if animations.len() > MAX_BONES as usize {
            return Err(AnimationError::TooManyBones(animations.len() as u32));
        }
        if animations.len() != self.bone_count as usize {
            return Err(AnimationError::BoneIndexOutOfRange(
                animations.len() as u32,
                self.bone_count,
            ));
        }
        if animations.len() != times.len() {
            return Err(AnimationError::BoneIndexOutOfRange(
                times.len() as u32,
                self.bone_count,
            ));
        }
        let mut out = Vec::with_capacity(self.bone_count as usize);
        for (i, (anim, t)) in animations.iter().zip(times.iter()).enumerate() {
            let m = anim.evaluate(*t);
            // Compose with inverse bind pose to get the world-space
            // bone transform for skinning. The shader does the
            // weighted sum of these per-vertex.
            out.push(m * self.inverse_bind_poses[i]);
        }
        Ok(out)
    }
}

impl Default for SkeletalMesh {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_skeletal_mesh_default_is_empty() {
        let m = SkeletalMesh::default();
        assert_eq!(m.bone_count, 0);
        assert!(m.bone_matrices.is_empty());
        assert!(m.inverse_bind_poses.is_empty());
    }

    #[test]
    fn test_skeletal_mesh_add_bone() {
        let mut m = SkeletalMesh::new();
        m.add_bone(Matrix4::identity()).unwrap();
        assert_eq!(m.bone_count, 1);
        assert_eq!(m.bone_matrices.len(), 1);
        assert_eq!(m.inverse_bind_poses.len(), 1);
    }

    #[test]
    fn test_skeletal_mesh_too_many_bones_returns_error() {
        let mut m = SkeletalMesh::new();
        for _ in 0..MAX_BONES {
            m.add_bone(Matrix4::identity()).unwrap();
        }
        // 257th bone should fail
        let result = m.add_bone(Matrix4::identity());
        assert!(matches!(result, Err(AnimationError::TooManyBones(_))));
    }

    #[test]
    fn test_skeletal_mesh_max_bones_is_256() {
        assert_eq!(MAX_BONES, 256);
    }

    #[test]
    fn test_evaluate_bone_transforms_with_mismatched_length_errors() {
        let m = SkeletalMesh::new();
        let anim = Animation::default();
        // bone_count is 0, so any non-zero input is wrong
        let result = m.evaluate_bone_transforms(&[&anim], &[0.0]);
        assert!(matches!(
            result,
            Err(AnimationError::BoneIndexOutOfRange(_, _))
        ));
    }

    #[test]
    fn test_evaluate_bone_transforms_with_identity_anim() {
        let mut m = SkeletalMesh::new();
        m.add_bone(Matrix4::identity()).unwrap();
        let anim = Animation::default();
        let result = m.evaluate_bone_transforms(&[&anim], &[0.0]).unwrap();
        assert_eq!(result.len(), 1);
        // With identity anim + identity inverse bind pose, the result
        // is identity.
        let expected: Matrix4<f32> = Matrix4::identity();
        assert_eq!(result[0], expected);
    }
}
