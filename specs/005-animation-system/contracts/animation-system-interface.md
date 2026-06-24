# API Contract: Animation System

**Date**: 2026-06-24
**Spec**: [../spec-animation-system.md](../spec-animation-system.md)
**Plan**: [../plan-animation-system.md](../plan-animation-system.md)

This contract documents the public API surface of the new animation
system. Changes from the source doc (`glam` → `cgmath`) are marked
**[adapted]**. New types added in this refactor are marked **[NEW]**.

## 1. `crates/animation/Cargo.toml` (NEW crate)

```toml
[package]
name = "animation"
version.workspace = true
edition.workspace = true

[dependencies]
cgmath = { workspace = true }
thiserror.workspace = true
tracing.workspace = true

[dev-dependencies]
approx = "0.5"
```

## 2. `crates/animation/src/lib.rs` (NEW)

### 2.1 Phase 1 — Basic types

```rust
use cgmath::{Matrix4, Vector3, Quaternion};

/// Single keyframe for a vec3 (position or scale) animation track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keyframe {
    pub time: f32,
    pub value: Vector3<f32>,
}

/// Animation asset: keyframe tracks for position, rotation, scale.
#[derive(Debug, Clone, Default)]
pub struct Animation {
    pub position_keys: Vec<Keyframe>,
    pub rotation_keys: Vec<RotKeyframe>,
    pub scale_keys: Vec<Keyframe>,
    pub duration: f32,
}

impl Animation {
    /// Evaluate the animation at the given time and return the model matrix.
    /// Returns identity if the animation is empty.
    pub fn evaluate(&self, time: f32) -> Matrix4<f32> {
        let _ = time;
        // See Phase 1.2 implementation in the plan.
    }
}

/// Per-instance animation playback state.
#[derive(Debug, Clone, Copy)]
pub struct AnimationPlayer {
    pub time: f32,
    pub looping: bool,
}

/// Linear interpolation between two vec3 values.
pub fn lerp(a: Vector3<f32>, b: Vector3<f32>, t: f32) -> Vector3<f32> {
    a + (b - a) * t
}
```

### 2.2 Phase 2 — Quaternion types

```rust
/// Single keyframe for a quaternion rotation track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotKeyframe {
    pub time: f32,
    pub value: Quaternion<f32>,
}

/// Spherical linear interpolation between two quaternions.
pub fn slerp(a: Quaternion<f32>, b: Quaternion<f32>, t: f32) -> Quaternion<f32> {
    a.slerp(b, t)
}
```

**[adapted]** Doc uses `glam::Quat::slerp`; cgmath's `Quaternion::slerp`
takes the same arguments and returns the same result.

### 2.3 Phase 3 — Blending

```rust
/// Linear blend between two vec3 values.
pub fn blend_vec3(a: Vector3<f32>, b: Vector3<f32>, t: f32) -> Vector3<f32> {
    a * (1.0 - t) + b * t
}
```

### 2.4 Phase 4 — Animator + ECS

```rust
/// Multi-animation state: current + optional next (blending).
pub struct Animator {
    pub current: Animation,
    pub next: Option<Animation>,
    pub blend_time: f32,
    pub blend_elapsed: f32,
    pub player: AnimationPlayer,
}

impl Animator {
    /// Create a new animator playing the given animation (no blend).
    pub fn new(animation: Animation) -> Self;

    /// Replace the current animation with a new one (no blend).
    pub fn play(&mut self, animation: Animation);

    /// Start blending to `next` over `duration` seconds.
    pub fn transition_to(&mut self, next: Animation, duration: f32);

    /// Advance the animation by `dt` seconds and return the model matrix.
    pub fn update(&mut self, dt: f32) -> Matrix4<f32>;

    /// True if currently blending between two animations.
    pub fn is_blending(&self) -> bool;
}
```

### 2.5 Phase 5 — Skeletal mesh (gated by `feature = "skeletal"`)

```rust
/// Maximum number of bones per skeletal mesh (soft cap).
pub const MAX_BONES: u32 = 256;

/// Skeletal mesh data: bone count, current bone matrices, inverse bind poses.
#[cfg(feature = "skeletal")]
pub struct SkeletalMesh {
    pub bone_count: u32,                       // <= MAX_BONES
    pub bone_matrices: Vec<Matrix4<f32>>,
    pub inverse_bind_poses: Vec<Matrix4<f32>>,
}

#[cfg(feature = "skeletal")]
impl SkeletalMesh {
    /// Evaluate bone transforms from per-bone animation times.
    /// Returns `AnimationError::BoneIndexOutOfRange` if any bone index
    /// exceeds `bone_count`.
    pub fn evaluate_bone_transforms(
        &self,
        animations: &[&Animation],
        times: &[f32],
    ) -> Result<Vec<Matrix4<f32>>, AnimationError>;
}
```

### 2.6 Phase 6 — Vulkan integration

```rust
pub mod vulkan {
    use cgmath::Matrix4;
    use engine_core::components::Transform;

    /// Returns the column-major 4x4 matrix for the per-frame UBO.
    /// Matches `Transform::to_matrix()` in `engine-core/src/components.rs`.
    pub fn model_matrix_ubo(transform: &Transform) -> [[f32; 4]; 4] {
        transform.to_matrix()
    }
}
```

**[adapted]** Doc shows `UBO { pub model: glam::Mat4 }`; we use the
existing `Transform::to_matrix()` which already returns `[[f32; 4]; 4]`.

## 3. `crates/engine-core/src/components.rs` (modified)

### 3.1 New component `[NEW]`

```rust
use animation::Animator;

/// Wrapper component that bridges ECS to `animation::Animator`.
/// Registered with the rollback registry so that animation playback
/// state (time, blend progress) is deterministic across peers.
#[derive(Debug, Clone)]
pub struct AnimatorComponent {
    pub animator: Animator,
}

impl Default for AnimatorComponent {
    fn default() -> Self {
        Self {
            animator: Animator::new(Animation::default()),
        }
    }
}
```

### 3.2 Modified `register_game_components`

```rust
pub fn register_game_components(registry: &mut rollback_net::registry::RollbackRegistry) {
    // ... existing registrations ...
    registry.register_with_clone::<AnimatorComponent>();
    registry.register_default_checksum::<AnimatorComponent>();
}
```

`AnimatorComponent` is always registered (not gated by a feature flag
— animation is a core subsystem). Skeletal mesh support is gated by
the `skeletal` feature flag in the `rend3` crate.

## 4. `crates/engine-core/src/systems.rs` (modified)

### 4.1 New system `[NEW]`

```rust
use animation::AnimatorComponent;
use ecs_core::world::World;

/// Per-frame system that updates all entities with an `Animator` and writes
/// the resulting transform to the ECS `Transform` component.
pub fn animation_system(world: &mut World, dt: f32) -> u64 {
    let mut count = 0u64;
    let entity_ids: Vec<_> = world
        .query::<AnimatorComponent>()
        .map(|(id, _)| id)
        .collect();
    for id in entity_ids {
        let mut animator = match world.get_mut::<AnimatorComponent>(id) {
            Some(a) => a,
            None => continue,
        };
        let model = animator.animator.update(dt);
        // Convert model matrix back to transform fields
        if let Some(transform) = world.get_mut::<Transform>(id) {
            // Decompose model into position/rotation/scale.
            // This is a helper, see Phase 4.3 in the plan.
            *transform = decompose_matrix(model, transform.clone());
        }
        count += 1;
    }
    count
}
```

The `decompose_matrix` helper breaks a `Matrix4<f32>` back into
`Transform { position, rotation, scale }`. This is a Phase 4.3
implementation detail.

## 5. `crates/rend3/src/mesh.rs` (modified)

### 5.1 Extended Vertex `[adapted + NEW fields]`

```rust
/// Vertex with optional skinning data.
#[derive(Copy, Clone, Debug, Default)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    /// Bone indices for skeletal animation. Defaults to [0, 0, 0, 0].
    /// `[adapted]` from `documentation/vulkanalia_full_animation_system.md`
    /// which used 4 indices + 4 weights. Same shape.
    pub bone_ids: [u32; 4],
    /// Bone weights. Defaults to [0, 0, 0, 0]. Sum should be 1.0 for
    /// skinning; non-skeletal meshes keep these at zero.
    pub weights: [f32; 4],
}
```

### 5.2 `generate_cube_mesh` update

The existing function is updated to set `bone_ids` and `weights` to
their default values (`[0, 0, 0, 0]`). No behavior change for non-skeletal
meshes.

## 6. `crates/rend3/src/renderer.rs` (modified, Phase 5)

### 6.1 Optional bone SSBO descriptor `[NEW]`

```rust
struct Renderer {
    // ... existing fields ...
    bone_descriptor_set_layout: Option<vk::DescriptorSetLayout>,
    bone_descriptor_pool: Option<vk::DescriptorPool>,
    bone_descriptor_set: Option<vk::DescriptorSet>,
    bone_ssbo: Option<vk::Buffer>,
    bone_ssbo_memory: Option<vk::DeviceMemory>,
    bone_ssbo_mapped: *mut u8,
}
```

When a `SkeletalMesh` is uploaded, the renderer creates a small SSBO
(bone_count * 64 bytes) and binds it as descriptor set binding 4. The
existing pipeline layout is extended to support this binding
optionally (descriptor set 1, binding 4).

When the entity has no `SkeletalMesh`, the binding is unused and the
shader's `weights = [0, 0, 0, 0]` causes no skinning.

## 7. `crates/rend3/shaders/triangle.vert` (modified, Phase 5)

### 7.1 Skinning additions `[adapted]`

The vertex shader gains:

```glsl
layout(set = 1, binding = 4) readonly buffer Bones {
    mat4 bones[];
} bone_buffer;

void main() {
    // ... existing position/normal/color computation ...

    // Skinning (Phase 5)
    mat4 skin =
        weights.x * bone_buffer.bones[bone_ids.x] +
        weights.y * bone_buffer.bones[bone_ids.y] +
        weights.z * bone_buffer.bones[bone_ids.z] +
        weights.w * bone_buffer.bones[bone_ids.w];

    gl_Position = ubo.proj * ubo.view * model * skin * vec4(inPosition, 1.0);
}
```

When `weights = [0, 0, 0, 0]`, `skin` is the zero matrix, and
`skin * position` is `vec4(0, 0, 0, 0)` — this would zero out the
vertex. To avoid this, the shader uses a conditional:

```glsl
mat4 skin;
if (weights.x + weights.y + weights.z + weights.w > 0.0) {
    skin = weights.x * bone_buffer.bones[bone_ids.x] + ...;
} else {
    skin = mat4(1.0);  // identity, no skinning
}
```

## 8. `crates/engine-core/Cargo.toml` (modified)

```toml
[dependencies]
# ... existing ...
animation = { path = "../animation" }
```

## 9. `crates/engine-core/src/lib.rs` (modified)

```rust
pub mod args;
pub mod components;
pub mod fps;
pub mod matchbox_session;  // from the rollback refactor
pub mod mod_entities;
pub mod mod_loading;
pub mod net;
pub mod systems;
// animation_system lives in systems.rs (no new module)
```

## 10. Migration compatibility

| Existing | New | Backward compat? |
|----------|-----|------------------|
| `Transform` component | unchanged | ✓ |
| `MeshRef` component | unchanged | ✓ |
| `Vertex` (no bone fields) | extended with `bone_ids` + `weights` | **Layout change**: existing glTF-loaded meshes need defaults set in the glTF loader |
| `generate_cube_mesh` | sets `bone_ids` and `weights` to defaults | ✓ |
| `register_game_components` | adds `AnimatorComponent` registration (always on) | ✓ |
| `world_to_renderables_system` | unchanged | ✓ |
| `render_frame` | optional bone SSBO upload (skipped when `feature = "skeletal"` is off) | ✓ |
| Descriptor set | new binding 4 (bone SSBO) — optional | ✓ (skipped when no skeletal mesh or `skeletal` feature is off) |
| `triangle.vert` shader | adds skinning math (no-op for `weights = [0, 0, 0, 0]`) | ✓ (skin code is inside `#ifdef SKELETAL` block) |

## 11. Error types

```rust
#[derive(Debug, thiserror::Error)]
pub enum AnimationError {
    #[error("animation has zero duration; cannot evaluate")]
    ZeroDuration,
    #[error("bone index {0} out of range (max {1}, cap is {MAX_BONES})")]
    BoneIndexOutOfRange(u32, u32),
    #[error("skeletal mesh has no bone matrices uploaded")]
    NoBonesUploaded,
    #[error("skeletal mesh has {0} bones; cap is {MAX_BONES}")]
    TooManyBones(u32),
}
```

## 12. Configuration / file format

There is no project-level configuration file. Animations are loaded
from glTF assets (in a future Phase 8) or created programmatically:

```rust
let idle_animation = Animation {
    position_keys: vec![Keyframe { time: 0.0, value: Vector3::zero() }],
    rotation_keys: vec![RotKeyframe { time: 0.0, value: Quaternion::identity() }],
    scale_keys: vec![Keyframe { time: 0.0, value: Vector3::from_value(1.0) }],
    duration: 1.0,
};
let mut animator = Animator::new(idle_animation);
let matrix = animator.update(0.016);  // 60 FPS delta
```

## 13. Error reporting

- `AnimationError` returned from public methods
- `tracing::warn!` for non-fatal issues (empty animation, 0 duration)
- `Result<_, AnimationError>` for programmatic access

## 14. Wire format (no changes)

There is no network protocol for animations. Animations are local
to the engine. The rollback subsystem (separate spec) syncs the
resulting `Transform` component across peers, not the animation
itself.
