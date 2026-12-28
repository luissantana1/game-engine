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

use super::animation::{Animation, RestPose};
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
    pub bone_parents: Vec<Option<usize>>,
    pub bone_bind_locals: Vec<Matrix4<f32>>,
    /// Each bone's rest transform relative to its parent, as authored in the
    /// source file (glTF node TRS). Used for channels an animation does not
    /// drive. Optional: when empty (or shorter than `bone_count`),
    /// `bone_bind_locals` is used instead. They usually agree, but the bind
    /// local of a bone whose parent was bound at a different scale (e.g.
    /// Mixamo `Hips` under a 0.01-scaled `_rootJoint`) carries that scale.
    pub bone_rest_locals: Vec<Matrix4<f32>>,
}

impl SkeletalMesh {
    /// Create a new empty skeletal mesh with no bones.
    pub fn new() -> Self {
        Self {
            bone_count: 0,
            bone_matrices: Vec::new(),
            inverse_bind_poses: Vec::new(),
            bone_parents: Vec::new(),
            bone_bind_locals: Vec::new(),
            bone_rest_locals: Vec::new(),
        }
    }

    /// Add a bone with the given inverse bind pose. Bone matrices are
    /// initialized to identity (they're updated by the animation
    /// system each frame).
    ///
    /// Returns `AnimationError::TooManyBones(n)` if adding this bone
    /// would exceed `MAX_BONES`.
    pub fn add_bone(&mut self, inverse_bind_pose: Matrix4<f32>) -> Result<(), AnimationError> {
        self.add_bone_with_parent(inverse_bind_pose, None)
    }

    /// Add a bone with a parent index. If `parent` is `None`, this is a root bone.
    pub fn add_bone_with_parent(
        &mut self,
        inverse_bind_pose: Matrix4<f32>,
        parent: Option<usize>,
    ) -> Result<(), AnimationError> {
        if self.bone_count >= MAX_BONES {
            return Err(AnimationError::TooManyBones(self.bone_count + 1));
        }
        // bind_local = parent_IBM * inv(IBM). For root: bind_local = inv(IBM).
        let bind_local = match parent {
            Some(pi) => {
                let parent_ibm = self
                    .inverse_bind_poses
                    .get(pi)
                    .copied()
                    .unwrap_or(Matrix4::identity());
                let inv = inverse_bind_pose.invert().unwrap_or_else(|| {
                    tracing::warn!(
                        "IBM for bone (parent={}) is non-invertible, falling back to identity",
                        pi
                    );
                    Matrix4::identity()
                });
                parent_ibm * inv
            }
            None => inverse_bind_pose.invert().unwrap_or_else(|| {
                tracing::warn!("IBM for root bone is non-invertible, falling back to identity");
                Matrix4::identity()
            }),
        };
        self.bone_matrices.push(Matrix4::identity());
        self.inverse_bind_poses.push(inverse_bind_pose);
        self.bone_parents.push(parent);
        self.bone_bind_locals.push(bind_local);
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
        self.evaluate_blended(animations, times, None)
    }

    /// Each bone's pose relative to its parent: a snapshot to blend from
    /// later (see [`SkeletalMesh::evaluate_blended`]).
    pub fn local_poses(&self, animations: &[&Animation], times: &[f32]) -> Vec<RestPose> {
        let n = self.bone_count as usize;
        (0..n.min(animations.len()).min(times.len()))
            .map(|i| {
                let bind = self.bone_bind_locals[i];
                if animations[i].is_empty() {
                    RestPose::from_matrix(&bind)
                } else {
                    let rest = self.bone_rest_locals.get(i).unwrap_or(&bind);
                    animations[i].sample_pose(times[i], &RestPose::from_matrix(rest))
                }
            })
            .collect()
    }

    /// Like [`SkeletalMesh::evaluate_bone_transforms`], part of the way
    /// from a snapshot: `blend_from` is the snapshot and how far to go
    /// from it to the animations (0..1).
    pub fn evaluate_blended(
        &self,
        animations: &[&Animation],
        times: &[f32],
        blend_from: Option<(&[RestPose], f32)>,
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
        let mut world_transforms: Vec<Option<Matrix4<f32>>> = vec![None; self.bone_count as usize];
        for (i, (anim, t)) in animations.iter().zip(times.iter()).enumerate() {
            // Compute the bone's LOCAL transform.
            // For animated bones: use the animation evaluator.
            // For un-animated bones: use the pre-computed bind-local
            // (the bone's rest pose relative to its parent).
            // Channels the animation does not drive (e.g. translation on
            // finger and shoulder bones that only animate rotation) keep
            // their rest value instead of collapsing to identity.
            let bind_local = self
                .bone_bind_locals
                .get(i)
                .copied()
                .unwrap_or(Matrix4::identity());
            let local = if anim.is_empty() {
                bind_local
            } else {
                let rest = self.bone_rest_locals.get(i).unwrap_or(&bind_local);
                anim.evaluate_with_rest(*t, &crate::RestPose::from_matrix(rest))
            };

            let local = match blend_from.and_then(|(from, k)| Some((from.get(i)?, k))) {
                Some((from, k)) => from.blend(&RestPose::from_matrix(&local), k).to_matrix(),
                None => local,
            };

            // Hierarchical world transform: compose parent * local.
            let world = match self.bone_parents.get(i).and_then(|p| *p) {
                Some(parent_idx) => {
                    world_transforms
                        .get(parent_idx)
                        .and_then(|w| *w)
                        .unwrap_or(Matrix4::identity())
                        * local
                }
                None => local,
            };
            world_transforms[i] = Some(world);

            // Bone matrix for shader = world_transform * IBM.
            let result = world * self.inverse_bind_poses[i];
            out.push(result);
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

    // Regression: Mixamo `Hips` sits under a `_rootJoint` bound at scale
    // 0.01, so its bind-local matrix carries that scale. Hips animates
    // translation and rotation but not scale; taking scale from the bind
    // local shrank the whole body 100x. The authored rest pose must win.
    #[test]
    fn missing_channels_prefer_authored_rest_pose() {
        use crate::Animation;
        use cgmath::{Quaternion, Vector3};

        let mut mesh = SkeletalMesh::new();
        let _ = mesh.add_bone_with_parent(Matrix4::identity(), None);
        mesh.bone_bind_locals[0] = Matrix4::from_scale(0.01);
        mesh.bone_rest_locals = vec![Matrix4::identity()];

        let mut anim = Animation::default();
        anim.add_rotation_key(0.0, Quaternion::new(1.0, 0.0, 0.0, 0.0));
        anim.add_position_key(0.0, Vector3::new(0.0, 1.0, 0.0));

        let out = mesh.evaluate_bone_transforms(&[&anim], &[0.0]).unwrap();
        // Unit scale from the authored rest pose, not 0.01.
        let x_axis = out[0].x.truncate();
        assert!((cgmath::InnerSpace::magnitude(x_axis) - 1.0).abs() < 1e-5);
    }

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
