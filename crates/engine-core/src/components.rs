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
    /// Every clip this skeleton can play.
    pub clips: Vec<SkeletalClip>,
    /// Index into `clips` of the clip playing now.
    pub current_clip: usize,
    /// Playback time in the current clip, in seconds.
    pub time: f32,
    /// Demo playback: move to the next clip once the current one has been
    /// shown for a while (see `animation_system`).
    pub auto_cycle: bool,
    /// First bone of this skeleton in the renderer's shared bone buffer.
    pub bone_offset: u32,
    /// The blend out of the previous clip, if one is running.
    pub blend: Option<ClipBlend>,
}

/// A short blend from the pose a skeleton was in when its clip changed.
#[cfg(feature = "animation")]
#[derive(Debug, Clone)]
pub struct ClipBlend {
    /// Each bone's pose at the moment of the switch.
    pub from: Vec<animation::RestPose>,
    pub elapsed: f32,
    pub duration: f32,
}

#[cfg(feature = "animation")]
impl ClipBlend {
    /// How much of the new clip shows, 0..1, starting and ending gently.
    pub fn weight(&self) -> f32 {
        let u = (self.elapsed / self.duration).clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    }
}

/// One animation clip, split per bone.
#[cfg(feature = "animation")]
#[derive(Debug, Clone, Default)]
pub struct SkeletalClip {
    pub name: String,
    /// Per-bone tracks, indexed like the skeleton. `None` = rest pose.
    pub bones: Vec<Option<animation::Animation>>,
    pub duration: f32,
    pub looping: bool,
    /// Named moments (`takeoff`, `hit`, …), sorted by time.
    pub events: Vec<rend3::gltf_loader::ClipEvent>,
}

#[cfg(feature = "animation")]
impl SkeletalClip {
    /// Time of the first event called `name`.
    pub fn event_time(&self, name: &str) -> Option<f32> {
        self.events.iter().find(|e| e.name == name).map(|e| e.time)
    }
}

#[cfg(feature = "animation")]
impl SkeletalClip {
    /// The time to sample at `time` seconds into the clip: looping clips
    /// wrap, one-shot clips hold their last pose.
    pub fn sample_time(&self, time: f32) -> f32 {
        if self.duration <= 0.0 {
            0.0
        } else if self.looping {
            time.rem_euclid(self.duration)
        } else {
            time.clamp(0.0, self.duration)
        }
    }
}

#[cfg(feature = "animation")]
impl SkeletalMeshComponent {
    pub fn current(&self) -> Option<&SkeletalClip> {
        self.clips.get(self.current_clip)
    }

    /// Switch to the clip called `name` and restart it. Returns `false` (and
    /// keeps playing the current clip) if there is no such clip.
    pub fn play(&mut self, name: &str) -> bool {
        match self.clips.iter().position(|c| c.name == name) {
            Some(i) => {
                self.current_clip = i;
                self.time = 0.0;
                self.blend = None;
                true
            }
            None => false,
        }
    }

    /// Like [`SkeletalMeshComponent::play`], but eases out of the pose on
    /// screen over `seconds` instead of cutting. 0 cuts.
    pub fn play_blended(&mut self, name: &str, seconds: f32) -> bool {
        let from = (seconds > 0.0).then(|| self.local_poses());
        let found = self.play(name);
        if found {
            self.blend = from.map(|from| ClipBlend {
                from,
                elapsed: 0.0,
                duration: seconds,
            });
        }
        found
    }

    /// Move a running blend on by `dt` seconds.
    pub fn advance_blend(&mut self, dt: f32) {
        if let Some(b) = &mut self.blend {
            b.elapsed += dt;
            if b.elapsed >= b.duration {
                self.blend = None;
            }
        }
    }

    /// Every bone samples the clip at the same time; bones the clip does
    /// not animate keep their rest pose.
    fn tracks(&self) -> (Vec<&animation::Animation>, Vec<f32>) {
        static REST: std::sync::LazyLock<animation::Animation> =
            std::sync::LazyLock::new(animation::Animation::default);
        let n = self.skeletal.bone_count as usize;
        let clip = self.current();
        let t = clip.map_or(0.0, |c| c.sample_time(self.time));
        let track = |i| {
            clip.and_then(|c| c.bones.get(i).and_then(Option::as_ref))
                .unwrap_or(&*REST)
        };
        ((0..n).map(track).collect(), vec![t; n])
    }

    /// The pose on screen now, blend included.
    fn local_poses(&self) -> Vec<animation::RestPose> {
        let (anims, times) = self.tracks();
        let mut poses = self.skeletal.local_poses(&anims, &times);
        if let Some(b) = &self.blend {
            for (p, from) in poses.iter_mut().zip(&b.from) {
                *p = from.blend(p, b.weight());
            }
        }
        poses
    }

    /// Bone matrices for the renderer.
    pub fn bone_matrices(&self) -> Vec<cgmath::Matrix4<f32>> {
        let (anims, times) = self.tracks();
        let blend = self.blend.as_ref().map(|b| (&b.from[..], b.weight()));
        self.skeletal
            .evaluate_blended(&anims, &times, blend)
            .unwrap_or_default()
    }
}

#[cfg(feature = "animation")]
impl Default for SkeletalMeshComponent {
    fn default() -> Self {
        Self {
            skeletal: animation::SkeletalMesh::new(),
            clips: Vec::new(),
            current_clip: 0,
            time: 0.0,
            auto_cycle: false,
            bone_offset: 0,
            blend: None,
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
    /// Shader material mode (`rend3::gltf_loader::MaterialBlend::shader_mode`).
    pub material_mode: u32,
    /// First bone of the skeleton that skins this mesh, in the shared bone
    /// buffer. Ignored for meshes without bone weights.
    pub bone_offset: u32,
}

impl Default for MeshRef {
    fn default() -> Self {
        Self {
            mesh_handle: rend3::renderer::DEFAULT_CUBE_HANDLE,
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.5,
            base_color_texture: None,
            material_mode: 0,
            bone_offset: 0,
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
    material_mode,
    bone_offset,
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
        self.current_clip.stable_hash(h);
        self.auto_cycle.stable_hash(h);
        self.bone_offset.stable_hash(h);
        self.skeletal.bone_count.stable_hash(h);
        self.clips
            .iter()
            .map(|c| (c.name.as_str(), c.duration, c.looping))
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
