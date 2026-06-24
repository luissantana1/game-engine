# Spec: Animation System (vulkanalia_full_animation_system)

**Date**: 2026-06-24
**Source doc**: [../../../documentation/vulkanalia_full_animation_system.md](../../../documentation/vulkanalia_full_animation_system.md)
**Plan**: [plan-animation-system.md](plan-animation-system.md)
**Contract**: [contracts/animation-system-interface.md](contracts/animation-system-interface.md)
**Status**: Draft (not implemented)

## Overview

A CPU-driven animation system that evaluates keyframe-based animations
(position, rotation, scale) and writes the resulting transform to the
`Transform` component each frame. The system supports blending between
two animations, quaternion-based rotation, and (in later phases)
skeletal animation via GPU skinning and frame-perfect fighting game
mechanics.

## Scope

In scope:
- `crates/animation/` — new crate
  - Phase 1: `Keyframe`, `Animation`, `AnimationPlayer`, `evaluate`
  - Phase 2: `RotKeyframe`, `slerp`, quaternion-based rotation
  - Phase 3: `blend` for two animations
  - Phase 4: `Animator` (current + next + blend_time), ECS component
  - Phase 5: skeletal mesh + bone matrices + skinning shader
  - Phase 6: `FrameData`, `Move`, `ActiveHitbox` (fighting game)
  - Phase 7: Vulkan UBO helper
- ECS integration in `crates/engine-core/`
- `rend3` changes: `Vertex` extended with `bone_ids` + `weights`,
  bone matrix descriptor binding, skinning vertex shader

Out of scope:
- glTF / asset import of animations (could be a Phase 8+ if needed)
- Inverse kinematics
- Morph targets / blend shapes
- Complex blending trees (multiple layers with masks)

## Public API

### `animation` crate

```rust
// === Phase 1 ===

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keyframe {
    pub time: f32,
    pub value: cgmath::Vector3<f32>,
}

#[derive(Debug, Clone, Default)]
pub struct Animation {
    pub position_keys: Vec<Keyframe>,
    pub rotation_keys: Vec<RotKeyframe>,  // see Phase 2
    pub scale_keys: Vec<Keyframe>,
    pub duration: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct AnimationPlayer {
    pub time: f32,
    pub looping: bool,
}

impl Animation {
    pub fn evaluate(&self, time: f32) -> cgmath::Matrix4<f32>;
}

// === Phase 2 ===

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotKeyframe {
    pub time: f32,
    pub value: cgmath::Quaternion<f32>,
}

pub fn slerp(a: cgmath::Quaternion<f32>, b: cgmath::Quaternion<f32>, t: f32)
    -> cgmath::Quaternion<f32>;

// === Phase 3 ===

pub fn blend_vec3(a: cgmath::Vector3<f32>, b: cgmath::Vector3<f32>, t: f32)
    -> cgmath::Vector3<f32>;

// === Phase 4 ===

pub struct Animator {
    pub current: Animation,
    pub next: Option<Animation>,
    pub blend_time: f32,        // duration of the blend
    pub blend_elapsed: f32,     // time elapsed in the blend
    pub player: AnimationPlayer,
}

impl Animator {
    pub fn new(animation: Animation) -> Self;
    pub fn play(&mut self, animation: Animation);
    pub fn transition_to(&mut self, next: Animation, duration: f32);
    pub fn update(&mut self, dt: f32) -> cgmath::Matrix4<f32>;
    /// True if currently blending between two animations.
    pub fn is_blending(&self) -> bool;
}

// === Phase 5 ===

pub struct SkeletalMesh {
    pub bone_count: u32,
    pub bone_matrices: Vec<cgmath::Matrix4<f32>>,
    pub inverse_bind_poses: Vec<cgmath::Matrix4<f32>>,
}

impl SkeletalMesh {
    pub fn evaluate_bone_transforms(
        &self,
        animations: &[&Animation],
        times: &[f32],
    ) -> Vec<cgmath::Matrix4<f32>>;
}

// === Phase 6 ===

pub struct FrameData {
    pub frame: u32,
    pub hitbox_active: bool,
}

pub struct Move {
    pub frames: Vec<FrameData>,
}

impl Move {
    /// Returns the FrameData active at the given animation time.
    pub fn current_frame(&self, animation_time: f32) -> Option<FrameData>;
}

// === Phase 7 ===

pub mod vulkan {
    /// Returns the column-major 4x4 matrix for the per-frame UBO.
    pub fn model_matrix_ubo(transform: &engine_core::components::Transform)
        -> [[f32; 4]; 4];
}
```

### `engine-core::components` (extensions)

```rust
use animation::Animator;

#[derive(Debug, Clone)]
pub struct AnimatorComponent {
    pub animator: Animator,
}

impl Default for AnimatorComponent {
    fn default() -> Self {
        Self { animator: Animator::new(Animation::default()) }
    }
}
```

### `engine-core::systems` (new system)

```rust
/// Per-frame system that updates all entities with an `Animator` and writes
/// the resulting transform to the ECS `Transform` component.
pub fn animation_system(world: &mut World, dt: f32) -> u64;
```

## Data model

```
   ┌────────────────┐
   │ Animation       │  Asset / loaded data
   │  - position_keys│  (vec<Keyframe>)
   │  - rotation_keys│  (vec<RotKeyframe>)
   │  - scale_keys   │  (vec<Keyframe>)
   │  - duration     │  (f32)
   └────────┬───────┘
            │ 1
            ▼
   ┌────────────────┐
   │ Animator        │  Per-entity state
   │  - current      │  (Animation)
   │  - next         │  (Option<Animation>)
   │  - blend_time   │  (f32)
   │  - blend_elapsed│  (f32)
   │  - player       │  (AnimationPlayer { time, looping })
   └────────┬───────┘
            │ 1
            ▼
   ┌────────────────┐
   │ AnimatorComponent│  ECS bridge
   │  (animator)     │  (Animator)
   └────────┬───────┘
            │ 1
            ▼
   ┌────────────────┐         ┌──────────────┐
   │ Transform       │  <----- │ animation_system
   │  - position     │  write  │ (per frame, dt)
   │  - rotation     │         │ updates animator,
   │  - scale        │         │ evaluates, writes
   └────────────────┘         └──────────────┘
                                          │
                                          ▼
                              (per SkeletalMesh + bones)
                              bone matrices → SSBO → vertex shader
```

## State transitions

```
   Animator transitions:
   ┌────────────────────┐
   │  playing (single)  │  ← initial state
   └────────┬───────────┘
            │ transition_to(next, dur)
            ▼
   ┌────────────────────┐
   │  blending          │  next: Some(...)
   │  (blend_time,...)  │  blend_elapsed: 0..blend_time
   └────────┬───────────┘
            │ blend_elapsed >= blend_time
            ▼
   ┌────────────────────┐
   │  playing (single)  │  next: None
   │  (current = old    │  current = old next
   │   next)            │
   └────────────────────┘
```

## Failure modes

| Failure | Detection | Recovery |
|---------|-----------|----------|
| `Animation` has empty keyframe vectors | `evaluate()` returns identity matrix | Log warning; entity stays at identity |
| `duration` is 0 | Division-by-zero in time-wrap | Return identity matrix; document `duration > 0` requirement |
| `blend_time` is 0 | Immediate transition (no blend) | Treat as instant snap; current = next |
| `SkeletalMesh` has more bones than the SSBO can hold | Return error from `evaluate_bone_transforms` | Log error; render without skinning (use identity) |
| Frame time in `Move` is past the last frame | `current_frame` returns `None` | Treat as no hitbox active; gameplay systems see "post-active" state |
| Animation time exceeds `duration` (non-looping) | Clamp to `duration` in `evaluate` | Entity stops at last keyframe |

## Dependencies

### New
- None in `Cargo.toml` workspace deps (cgmath already there)
- `animation` crate uses `cgmath = { workspace = true }`

### Modified
- `crates/engine-core/Cargo.toml`: add `animation = { path = "../animation" }`
- `crates/rend3/Cargo.toml`: add bone-related types
- `crates/rend3/src/mesh.rs`: `Vertex` gets `bone_ids` + `weights` fields
- `crates/rend3/src/renderer.rs`: optional bone SSBO descriptor
- `crates/rend3/shaders/triangle.vert` (or new `skinned.vert`): skinning math

## Wire format / data layout

### Vertex format (Phase 5)
```rust
// Current
#[derive(Copy, Clone, Debug, Default)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
}

// New (Phase 5)
#[derive(Copy, Clone, Debug, Default)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    pub bone_ids: [u32; 4],   // NEW (defaults to [0, 0, 0, 0])
    pub weights: [f32; 4],   // NEW (defaults to [0, 0, 0, 0])
}
```

**Default behavior**: For non-skeletal meshes, `weights = [0, 0, 0, 0]`,
which means no skinning. The vertex shader falls back to `position`
unchanged.

### Bone matrix SSBO layout (Phase 5)
```glsl
layout(set = 1, binding = 4) readonly buffer Bones {
    mat4 bones[];
};
```

Each `mat4` is column-major (matches cgmath `Matrix4`).

## Acceptance criteria

- [ ] Phase 1 — `Keyframe`, `Animation`, `AnimationPlayer`, `evaluate`
- [ ] Phase 2 — `RotKeyframe`, `slerp`, quaternion rotation
- [ ] Phase 3 — `blend_vec3` function
- [ ] Phase 4 — `Animator`, `AnimatorComponent`, `animation_system`
- [ ] Phase 4 — `Animator` registered with rollback registry
- [ ] Phase 5 — `Vertex.bone_ids` / `Vertex.weights` added
- [ ] Phase 5 — `SkeletalMesh` struct + bone evaluation
- [ ] Phase 5 — vertex shader updated with skinning math
- [ ] Phase 5 — bone matrix SSBO descriptor binding
- [ ] Phase 6 — `FrameData`, `Move`, `ActiveHitbox` (game-specific)
- [ ] Phase 7 — `vulkan::model_matrix_ubo` helper
- [ ] 20+ new unit tests across all phases
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` clean
- [ ] `cargo test --workspace` 100% pass rate
- [ ] `cargo run --bin engine-core` smoke test (engine starts + 30s no crash)

## Test plan

### Phase 1
- `test_keyframe_default`: time=0, value=zero vector
- `test_animation_evaluate_empty`: empty animation returns identity
- `test_animation_evaluate_single_keyframe`: time at 0 and past duration
- `test_animation_evaluate_lerp_midpoint`: t=0.5 between two keyframes
- `test_animation_evaluate_looping`: time > duration wraps to time % duration

### Phase 2
- `test_rot_keyframe_default`: identity quaternion
- `test_slerp_identity`: slerp of two identity quats = identity
- `test_slerp_halfway`: slerp(identity, 180°, 0.5) ≈ 90° rotation

### Phase 3
- `test_blend_vec3_halfway`: blend((0,0,0), (2,0,0), 0.5) = (1,0,0)

### Phase 4
- `test_animator_new`: initial state
- `test_animator_play`: replaces current
- `test_animator_transition_to`: starts blending
- `test_animator_update_during_blend`: blends and finishes
- `test_animator_is_blending`: true during transition

### Phase 5
- `test_skeletal_mesh_evaluate_bone_transforms`: 1 bone, identity
- `test_skeletal_mesh_default`: empty mesh
- `test_vertex_with_bone_ids`: default = no skinning

### Phase 6
- `test_move_current_frame_middle`: active frame
- `test_move_current_frame_past_end`: returns None

### Phase 7
- `test_model_matrix_ubo_translation`: matches `Transform::to_matrix()`

## Migration compatibility

| Existing | New | Compatibility |
|----------|-----|---------------|
| `Transform` component | unchanged (animation just writes to it) | Backward compatible |
| `Vertex` (no bone fields) | extended with `bone_ids` + `weights` | **Breaking layout change**. Existing mesh assets are loaded from glTF; the glTF loader (`rend3/src/gltf_loader.rs`) needs to set these fields to defaults when not present. For procedural meshes (`generate_cube_mesh`), the defaults are `[0, 0, 0, 0]`. |
| `world_to_renderables_system` (existing) | unchanged (reads `Transform`, doesn't care if it was set by `animation_system` or directly) | Backward compatible |
| `RenderQueue` | unchanged | Backward compatible |
| Vulkan descriptor set | new binding 4 (bone SSBO) for skeletal; absent for non-skeletal | **Breaking pipeline layout change**. Existing meshes with no `SkeletalMesh` skip the binding; skeletal meshes add it. The pipeline must handle both cases. |

## Open questions

See plan-animation-system.md § Open questions. In short:
1. New workspace member `crates/animation/` or inside `rend3`?
2. Skeletal mesh opt-in via feature flag?
3. Fighting game frame system: Phase 6 of this refactor or separate spec?
4. >100 bones: how to handle SSBO size limits?
5. Should `Animator` itself be registered with the rollback registry?
