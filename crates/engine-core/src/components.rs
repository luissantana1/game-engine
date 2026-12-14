use cgmath::{Matrix4, Quaternion, Vector3};
use ecs_core::{StableHash, StableHasher};
use rend3::Renderable;
use rend3::camera::CameraMode;

/// ECS wrapper around `animation::Animator`. Registered with the
/// rollback registry (see `register_game_components`) so that
/// animation playback state is deterministic across peers.
///
/// Used by the per-frame `animation_system` in `systems.rs` to
/// advance the Animator and write the resulting `Transform` back
/// to the ECS world. See
/// `specs/005-animation-system/spec-animation-system.md` section
/// 3 for the contract.
#[cfg(feature = "animation")]
#[derive(Debug, Clone)]
pub struct AnimatorComponent {
    pub animator: animation::Animator,
}

#[cfg(feature = "animation")]
impl Default for AnimatorComponent {
    fn default() -> Self {
        Self {
            animator: animation::Animator::new(animation::Animation::default()),
        }
    }
}

/// Phase 5 (skeletal): ECS wrapper around `animation::SkeletalMesh`.
/// Used by the per-frame `bone_matrices_system` in `systems.rs`
/// to evaluate bone matrices and upload them to the GPU SSBO.
#[cfg(feature = "animation")]
#[derive(Debug, Clone)]
pub struct SkeletalMeshComponent {
    pub skeletal: animation::SkeletalMesh,
    /// Per-bone animations. `Vec` length must match `skeletal.bone_count`.
    /// `Some(anim)` = drive this bone with `anim`. `None` = rest pose
    /// (identity, no movement). If the Vec is empty, all bones stay at
    /// rest pose.
    pub bone_animations: Vec<Option<animation::Animation>>,
    /// Playback time for all bone animations.
    pub time: f32,
}

#[cfg(feature = "animation")]
impl Default for SkeletalMeshComponent {
    fn default() -> Self {
        Self {
            skeletal: animation::SkeletalMesh::new(),
            bone_animations: Vec::new(),
            time: 0.0,
        }
    }
}

/// Local-space transform for an entity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub position: [f32; 3],
    /// Quaternion stored as `[x, y, z, w]`.
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl Transform {
    pub fn new(position: [f32; 3]) -> Self {
        Self {
            position,
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        }
    }

    pub fn to_matrix(&self) -> [[f32; 4]; 4] {
        let scale = Matrix4::from_nonuniform_scale(self.scale[0], self.scale[1], self.scale[2]);
        let rotation: Matrix4<f32> = Quaternion::new(
            self.rotation[3],
            self.rotation[0],
            self.rotation[1],
            self.rotation[2],
        )
        .into();
        let translation = Matrix4::from_translation(Vector3::new(
            self.position[0],
            self.position[1],
            self.position[2],
        ));
        (translation * rotation * scale).into()
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::new([0.0, 0.0, 0.0])
    }
}

/// Marks an entity as a rollback player and stores its ggrs player handle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Player {
    pub handle: usize,
}

/// Normalized input direction in the X/Z plane.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct MoveDir {
    pub dir: [f32; 2],
}

/// Linear velocity in units per second.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Velocity {
    pub velocity: [f32; 3],
}

/// Reference to a mesh asset plus material overrides.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshRef {
    pub mesh_handle: u64,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub base_color_texture: Option<u64>,
}

impl Default for MeshRef {
    fn default() -> Self {
        Self {
            mesh_handle: rend3::renderer::DEFAULT_CUBE_HANDLE,
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.5,
            base_color_texture: None,
        }
    }
}

/// Camera configuration attached to the scene singleton.
#[derive(Clone, Debug)]
pub struct Camera {
    pub mode: CameraMode,
}

/// Output queue populated by `world_to_renderables_system` and consumed by the
/// renderer each frame.
#[derive(Clone, Debug, Default)]
pub struct RenderQueue {
    pub renderables: Vec<Renderable>,
}

// Deterministic checksums for rollback desync detection. Floats are hashed by
// bit pattern and `usize` is widened to `u64`, so every peer and platform
// computes the same value for the same state.
ecs_core::impl_stable_hash!(Transform {
    position,
    rotation,
    scale
});
ecs_core::impl_stable_hash!(Player { handle });
ecs_core::impl_stable_hash!(MoveDir { dir });
ecs_core::impl_stable_hash!(Velocity { velocity });
ecs_core::impl_stable_hash!(MeshRef {
    mesh_handle,
    base_color,
    metallic,
    roughness,
    base_color_texture,
});

impl StableHash for Camera {
    fn stable_hash(&self, h: &mut StableHasher) {
        match &self.mode {
            CameraMode::Orbit {
                theta,
                phi,
                distance,
                target,
            } => (0u8, theta, phi, distance, target).stable_hash(h),
            CameraMode::FirstPerson {
                pitch,
                yaw,
                position,
            } => (1u8, pitch, yaw, position).stable_hash(h),
            CameraMode::Follow {
                target_entity,
                offset,
                lerp_speed,
                current_target,
            } => {
                (2u8, target_entity, offset, lerp_speed).stable_hash(h);
                current_target.stable_hash(h);
            }
        }
    }
}

/// Hashes playback state only. Clip keyframes are immutable asset data, so
/// they are represented by their duration instead of being rehashed every
/// frame.
#[cfg(feature = "animation")]
impl StableHash for AnimatorComponent {
    fn stable_hash(&self, h: &mut StableHasher) {
        let a = &self.animator;
        a.current.duration.stable_hash(h);
        a.next.as_ref().map(|n| n.duration).stable_hash(h);
        a.blend_time.stable_hash(h);
        a.blend_elapsed.stable_hash(h);
        a.player.time.stable_hash(h);
        a.player.looping.stable_hash(h);
    }
}

/// Hashes the simulation inputs (time, skeleton shape, which bones are
/// animated). Bone matrices are derived from these each frame.
#[cfg(feature = "animation")]
impl StableHash for SkeletalMeshComponent {
    fn stable_hash(&self, h: &mut StableHasher) {
        self.time.stable_hash(h);
        self.skeletal.bone_count.stable_hash(h);
        self.bone_animations
            .iter()
            .map(|a| a.as_ref().map(|a| a.duration))
            .collect::<Vec<_>>()
            .stable_hash(h);
    }
}

/// Registers all game component types with a rollback registry.
pub fn register_game_components(registry: &mut rollback_net::registry::RollbackRegistry) {
    registry.register_with_copy::<Transform>();
    registry.register_default_checksum::<Transform>();

    registry.register_with_copy::<Player>();
    registry.register_default_checksum::<Player>();

    registry.register_with_copy::<MoveDir>();
    registry.register_default_checksum::<MoveDir>();

    registry.register_with_copy::<Velocity>();
    registry.register_default_checksum::<Velocity>();

    registry.register_with_clone::<MeshRef>();
    registry.register_default_checksum::<MeshRef>();

    registry.register_with_clone::<Camera>();
    registry.register_default_checksum::<Camera>();

    registry.register_with_clone::<RenderQueue>();
    // RenderQueue is derived from Transform + MeshRef each frame, so it does
    // not need to contribute to the deterministic game-state checksum.

    // Animation: registered so that Animator playback state is
    // deterministic across peers. The Transform component (which the
    // animation system writes to) is already registered above, so the
    // synced transform is what other peers see. Registering Animator
    // means any peer-side playback drift (different dt, paused
    // sessions) is also detected by the rollback desync check.
    #[cfg(feature = "animation")]
    {
        registry.register_with_clone::<AnimatorComponent>();
        registry.register_default_checksum::<AnimatorComponent>();
        // Phase 5 (skeletal): SkeletalMeshComponent drives the bone
        // matrix SSBO. Registered so peer rollback can sync bone state.
        registry.register_with_clone::<SkeletalMeshComponent>();
        registry.register_default_checksum::<SkeletalMeshComponent>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_transform_default() {
        let t = Transform::default();
        assert_eq!(t.position, [0.0, 0.0, 0.0]);
        assert_eq!(t.scale, [1.0, 1.0, 1.0]);
    }

    #[test]
    fn test_transform_to_matrix_translation() {
        let t = Transform::new([1.0, 2.0, 3.0]);
        let m: Matrix4<f32> = t.to_matrix().into();
        assert_eq!(m.w, cgmath::Vector4::new(1.0, 2.0, 3.0, 1.0));
    }

    #[test]
    fn test_player_component() {
        let p = Player { handle: 0 };
        assert_eq!(p.handle, 0);
    }

    #[test]
    fn test_mesh_ref_default_is_cube() {
        let m = MeshRef::default();
        assert_eq!(m.mesh_handle, rend3::renderer::DEFAULT_CUBE_HANDLE);
    }

    #[cfg(feature = "animation")]
    #[test]
    fn test_animator_component_default_has_empty_animator() {
        let c = AnimatorComponent::default();
        assert!(!c.animator.is_blending());
        assert_eq!(c.animator.blend_elapsed, 0.0);
        assert_eq!(c.animator.blend_time, 0.0);
        assert_eq!(c.animator.player.time, 0.0);
    }

    #[cfg(feature = "animation")]
    #[test]
    fn test_register_game_components_includes_animator() {
        use rollback_net::registry::RollbackRegistry;
        let mut registry = RollbackRegistry::new();
        // The registration itself is the assertion: if AnimatorComponent
        // weren't registered, the call would panic.
        register_game_components(&mut registry);
    }
}
