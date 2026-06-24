# Implementation Plan: Animation System (vulkanalia_full_animation_system)

**Date**: 2026-06-24
**Source doc**: [../../../documentation/vulkanalia_full_animation_system.md](../../../documentation/vulkanalia_full_animation_system.md)
**Spec**: [spec-animation-system.md](spec-animation-system.md)
**Contract**: [contracts/animation-system-interface.md](contracts/animation-system-interface.md)

## Goal

Implement the 6-phase animation system described in
`vulkanalia_full_animation_system.md` as a new `crates/animation/`
crate, integrated with our existing `rend3` renderer and
`engine-core` ECS. The animation system is a CPU-driven system that
evaluates animations and writes the resulting transform to the
`Transform` component each frame.

## Key adaptations from the source doc

The source doc uses **glam** (Vec3, Mat4, Quat). Our project uses
**cgmath 0.18**. All glam types map to cgmath:
- `glam::Vec3` → `cgmath::Vector3<f32>`
- `glam::Mat4` → `cgmath::Matrix4<f32>`
- `glam::Quat` → `cgmath::Quaternion<f32>` (or `[f32; 4]` array, which
  our `Transform` already uses)

Our `Transform` component (in `engine-core`) already stores:
- `position: [f32; 3]`
- `rotation: [f32; 4]` (quaternion as `[x, y, z, w]`)
- `scale: [f32; 3]`

This means **Phase 1 and Phase 2 are partially done** — the storage
exists, but the evaluation logic (Keyframe, Animation, AnimationPlayer)
does not.

## Current state

✓ `Transform` component exists in `crates/engine-core/src/components.rs`
  with `position`, `rotation` (quaternion `[x,y,z,w]`), `scale`, and
  `to_matrix()` method
✓ `Quaternion<f32>` from `cgmath` is used in `Transform::to_matrix()`
✓ `MeshRef` component for mesh binding
✗ No `Keyframe`, `Animation`, `AnimationPlayer` structs
✗ No `Anim` (or `Animator`) component for ECS integration
✗ No animation system that drives `Transform` each frame
✗ No skeletal animation support (vertex format doesn't include bone_ids/weights)
✗ No frame-perfect fighting game system

## Gaps vs. the source doc

| # | Gap | Doc phase | Effort |
|---|-----|-----------|--------|
| 1 | No `Keyframe` / `Animation` / `AnimationPlayer` types | 1 | S |
| 2 | No `evaluate(anim, time)` function | 1 | S |
| 3 | No `RotKeyframe` + `slerp` helper (quaternion animation) | 2 | S |
| 4 | No animation blending (`blend(a, b, t)`) | 3 | S |
| 5 | No `Animator` struct (current + next + blend_time) | 4 | S |
| 6 | No ECS integration (system that drives `Transform` per frame) | 4 | M |
| 7 | No `Vertex.bone_ids` / `Vertex.weights` (skeletal) | 5 | L |
| 8 | No bone matrix SSBO / uniform buffer in shader | 5 | L |
| 9 | No skeletal shader (vertex shader skinning code) | 5 | M |
| 10 | No `FrameData` + `Move` (fighting game frame system) | 6 | M |
| 11 | No Vulkan integration helper (`UBO { model: glam::Mat4 }`) | "Vulkan Integration" | XS |

**Effort scale**: XS = < 30 min, S = 30 min – 2 hr, M = 2 – 4 hr, L = 4+ hr

## Implementation phases

### Phase 1: Basic transform animation (S, 3 sub-steps)

**Goal**: Stand up `Keyframe`, `Animation`, `AnimationPlayer`, and
`evaluate(anim, time)` in a new `crates/animation/` crate.

1. **1.1** — Create `crates/animation/Cargo.toml` with `cgmath = "0.18"`
   as the only dependency. Set up `lib.rs` module structure.
2. **1.2** — Add `Keyframe { time: f32, value: Vector3<f32> }`,
   `Animation { position_keys, rotation_keys, scale_keys, duration }`,
   `AnimationPlayer { time: f32, looping: bool }`, and the
   `lerp` + `evaluate` functions. Use cgmath `Vector3`, `Matrix4`.
   Adapt the doc's `from_euler` → use the existing
   `Transform::to_matrix()` approach.
3. **1.3** — Tests: 5+ tests (empty animation, single keyframe,
   mid-interpolation, end-of-animation, looping wrap).

### Phase 2: Quaternion rotation (S, 2 sub-steps)

**Goal**: Replace Euler-based rotation with quaternion keyframes +
slerp.

1. **2.1** — Add `RotKeyframe { time: f32, value: Quaternion<f32> }`,
   `slerp(a, b, t)` (uses cgmath's `Quaternion::slerp`).
2. **2.2** — Update `Animation` to use `Vec<RotKeyframe>` for
   `rotation_keys` (breaking change to the Phase 1 type; flag as
   `AnimationV2` or migrate).

### Phase 3: Animation blending (S, 2 sub-steps)

**Goal**: Implement `blend(a, b, t)` for two animations.

1. **3.1** — Add `blend(a, b, t)` for `Vector3` (and for `Quaternion`
   via slerp with weight).
2. **3.2** — Tests: 2+ tests (mid-blend, edge values).

### Phase 4: Multi-animation system + ECS integration (M, 4 sub-steps)

**Goal**: Add `Animator` component (current + next + blend_time), wire
it into the ECS as a system that drives `Transform` each frame.

1. **4.1** — Add `Animator` struct in `animation::Animator` with
   `current: Animation`, `next: Option<Animation>`, `blend_time: f32`,
   `blend_elapsed: f32`. Methods: `play(anim)`, `transition_to(anim,
   duration)`, `update(dt)`.
2. **4.2** — Add ECS component `engine_core::components::Animator`
   (wraps `animation::Animator`).
3. **4.3** — Add `animation_system` in `engine-core/src/systems.rs`:
   queries all entities with `Animator + Transform`, calls
   `animator.update(dt)`, applies the resulting `Transform` matrix.
4. **4.4** — Register `Animator` in `register_game_components` so it's
   rollback-aware (since `Transform` is registered, the animated
   transform syncs across peers).

### Phase 5: Skeletal animation (GPU skinning) (L, 6 sub-steps)

**Goal**: Add bone IDs + weights to `Vertex`, write skinning code in
the vertex shader, manage bone matrices on CPU.

1. **5.1** — Extend `rend3::Vertex` to include `bone_ids: [u32; 4]` and
   `weights: [f32; 4]`. Default to `[0, 0, 0, 0]` and `[0, 0, 0, 0]`
   respectively. Update `mesh.rs::generate_cube_mesh` to set these
   defaults. Update the vertex shader (`shaders/triangle.vert` or its
   new skinning-aware variant) to read the bone attributes.
2. **5.2** — Add a `SkeletalMesh` struct in `rend3` that holds:
   `bone_count: u32`, `bone_matrices: Vec<Matrix4<f32>>`,
   `inverse_bind_poses: Vec<Matrix4<f32>>`, and the mesh's rest pose
   vertex data.
3. **5.3** — Add a new descriptor set binding in the graphics pipeline
   (binding 4) for bone matrices as an SSBO (`storage_buffer`,
   `ShaderStageFlags::VERTEX`). Update the pipeline layout and the
   descriptor pool size.
4. **5.4** — Write the skinning shader code (the doc shows the
   equation: `mat4 skin = weight0 * bones[id0] + weight1 * bones[id1] +
   weight2 * bones[id2] + weight3 * bones[id3]`). Apply after the
   existing `model * position` line, so final position is
   `model * skin * position`.
5. **5.5** — Add a `BoneMatrices` system in `engine-core` that
   evaluates bone transforms (using the animation system from Phase 4
   on a per-bone hierarchy) and uploads them to the GPU SSBO before
   `render_frame`.
6. **5.6** — Tests: 2+ tests (skinning math correctness, bone
   hierarchy evaluation).

### Phase 6: Fighting game frame system (M, 3 sub-steps)

**Goal**: Add `FrameData` + `Move` for frame-perfect fighting game
mechanics (hitbox sync with animation frames).

1. **6.1** — Add `FrameData { frame: u32, hitbox_active: bool }` and
   `Move { frames: Vec<FrameData> }` types in `animation::combat`.
2. **6.2** — Add a `current_frame()` method on `Move` that returns
   the active `FrameData` for the current animation time.
3. **6.3** — Add an `ActiveHitbox` ECS component that holds the
   current hitbox state (read by the gameplay systems for collision
   detection). Wire it up so the animation time drives the active
   frame.

### Phase 7: Vulkan integration helper (XS, 1 sub-step)

**Goal**: Provide a helper that the renderer uses to upload the model
matrix to the per-frame UBO.

1. **7.1** — Add `animation::vulkan::model_matrix_ubo(transform:
   &Transform) -> [[f32; 4]; 4]` that returns the column-major matrix
   for the UBO. The renderer already does this; the helper is a
   thin wrapper for consistency.

## Order of execution

1. Phase 1 (basic transform animation) — foundation
2. Phase 2 (quaternion rotation) — extends Phase 1
3. Phase 3 (blending) — extends Phase 1+2
4. Phase 4 (multi-animation + ECS) — first usable in-game
5. Phase 5 (skeletal animation) — biggest, depends on Phase 4
6. Phase 6 (fighting game frame system) — game-specific, optional for v1
7. Phase 7 (Vulkan integration helper) — wraps up the rendering side

## Estimated total effort

| Phase | Effort | Sub-steps |
|-------|--------|-----------|
| 1 — Basic transform | S | 3 |
| 2 — Quaternions | S | 2 |
| 3 — Blending | S | 2 |
| 4 — Multi-anim + ECS | M | 4 |
| 5 — Skeletal | L | 6 |
| 6 — Frame system | M | 3 |
| 7 — Vulkan integration | XS | 1 |
| **Total** | **~3-4 days** | **21 sub-steps** |

## Per-step workflow (matches user preference)

For each sub-step:
1. **build** — `cargo build` to verify compilation
2. **debug output** — show relevant output
3. **fix if needed** — address any errors
4. **test** — wait for user to test
5. **commit + push** — on user "yes"

## Out of scope (deferred)

- **Asset import pipeline** (gltf skins, animations): the doc says
  "Build each phase incrementally" and "Keep CPU-driven first, then
  move to GPU". Loading animations from glTF is a separate concern
  (could be Phase 8+ if needed).
- **Inverse kinematics**: not in the source doc.
- **Morph targets / blend shapes**: not in the source doc.
- **Animation events / timeline markers** (Unity-style): not in the
  source doc.
- **Animation blending trees** (multiple layers with masks): the
  source doc has a simple `Animator` with one `current` and one
  `next`. Complex blending trees are out of scope.

## Risks

| Risk | Likelihood | Impact | Mitigation |
|------|-----------|--------|------------|
| cgmath Quaternion slerp differs from glam | L | L | Test the slerp output against known values |
| Bone matrix SSBO descriptor requires pipeline layout change | M | M | Phase 5 has fallback: put bones in push constants (max 256 bytes) instead of SSBO |
| Fighting game frame system scope creep | M | M | Defer to v2; ship Phase 1-5 only |
| Per-frame animation update cost (CPU) | L | M | For >1000 entities, add a "dirty" flag to skip non-animated entities |
| Vertex format change breaks existing mesh assets | M | M | Default bone_ids to `[0,0,0,0]` so existing meshes still work; add a feature flag for skeletal meshes |

## Open questions

1. Should the animation crate be a new workspace member (`crates/animation/`)
   or live inside `rend3` (renderer-coupled)?
2. Should skeletal meshes be opt-in via a feature flag (so simple cube
   renders stay fast)?
3. Should the fighting game frame system be Phase 6 of this refactor
   or moved to a separate "combat" spec?
4. Inverse bind poses: stored per-bone on CPU, uploaded per-frame to
   the SSBO. Acceptable for ≤100 bones; needs a different approach
   for >100.
5. Should the `Animator` component itself be registered with the
   rollback registry (for `blend_time` + `blend_elapsed` to sync across
   peers)?

## References

- [Source doc](../../../documentation/vulkanalia_full_animation_system.md)
- `crates/engine-core/src/components.rs` — current `Transform` + `MeshRef`
- `crates/rend3/src/mesh.rs` — current `Vertex` struct (no bone attrs)
- `crates/rend3/shaders/triangle.vert` — current vertex shader
- `crates/engine-core/src/systems.rs` — current systems
- `crates/rollback-net/src/registry.rs` — `register_with_copy` /
  `register_with_clone` for component registration
