# Tutorial Map: Building a Simple Engine → Our Codebase

Chapter-by-chapter mapping of the [Building a Simple Engine](https://docs.vulkan.org/tutorial/latest/Building_a_Simple_Engine/introduction.html) tutorial to our Rust codebase.

---

## Ch.1 — Engine Architecture

| Section | Our File(s) | Status | Notes |
|---------|-------------|--------|-------|
| 1.1 Introduction | — | — | Read for context |
| 1.2 Architectural patterns | — | — | BSE uses C++20 modules, vk::raii; we use Rust vulkanalia (non-RAII) |
| 1.3 Component systems | `ecs-core/src/` | ✓ | Our archetype ECS is more advanced than BSE's simple `Entity::AddComponent<T>()` |
| 1.4 Resource management | `rend3/src/resource.rs` | [ ] | Implement per 000 T-111 |
| 1.5 Rendering pipeline | `rend3/src/renderer.rs` | [~] | Scene/Renderable defined but unused. Need to wire into render_frame (000 T-103) |
| 1.6 Event systems | `rend3/src/event.rs` | [ ] | Implement per 000 T-112 |

## Ch.2 — Camera Transformations

| Section | Our File(s) | Status | Notes |
|---------|-------------|--------|-------|
| 2.1 Introduction | — | — | Read for context |
| 2.2 Math foundations | `camera.rs` | — | Already using cgmath; BSE uses glm |
| 2.3 Transformation matrices | `camera.rs` | — | cgmath equivalents exist for all glm functions |
| 2.4 Camera implementation | `camera.rs` | [ ] | Add orbit/FPS/follow modes (000 T-305) |
| 2.5 Vulkan integration | `renderer.rs`, `camera.rs` | [~] | CameraParams struct exists, but no view_matrix/projection_matrix methods (000 T-104) |

## Ch.3 — Lighting & Materials

| Section | Our File(s) | Status | Notes |
|---------|-------------|--------|-------|
| 3.1 Introduction | — | — | Read for context |
| 3.2 Lighting models | `shaders/triangle.frag` | [ ] | Implement PBR: ambient + diffuse (Lambert) + specular (GGX) (000 T-301) |
| 3.3 Push constants | `shaders/`, `renderer.rs` | [ ] | Add push constants for material data (000 T-302) |
| 3.4 Lighting implementation | `light.rs`, `shaders/` | [~] | Light types defined but not wired to shader (000 T-303) |
| 3.5 Vulkan integration | `renderer.rs` | [ ] | Uniform buffer updates for lights |
| 3.7 Shadows | `shaders/`, `renderer.rs` | [ ] | Depth pass + PCF (000 T-304) |

## Ch.4 — GUI

| Section | Our File(s) | Status | Notes |
|---------|-------------|--------|-------|
| 4.1 Introduction | — | — | Read for context |
| 4.2 ImGui setup | `rend3/src/gui.rs` | [ ] | Integrate `imgui` + `imgui-winit` + `imgui-vulkanalia` crates |
| 4.3 Input handling | `engine-core/src/main.rs` | [ ] | Forward winit events to ImGui |
| 4.4 UI elements | `rend3/src/gui.rs` | [ ] | Frame stats, entity list, material debug |
| 4.5 Vulkan integration | `rend3/src/renderer.rs` | [ ] | ImGui draw commands in render pass |

## Ch.5 — Loading Models

| Section | Our File(s) | Status | Notes |
|---------|-------------|--------|-------|
| 5.1 Introduction | — | — | Read for context |
| 5.2 Project setup | `Cargo.toml` | [ ] | Add `gltf` crate dependency |
| 5.3 Model system | `rend3/src/mesh.rs` | [~] | `MeshData`/`MeshHandle` ready; need to wire to GPU (000 T-101) |
| 5.4 Loading glTF | `rend3/src/gltf_loader.rs` | [~] | Stub only (000 T-107) |
| 5.5 PBR rendering | `gltf_loader.rs`, `renderer.rs` | [ ] | Load PBR material params (000 T-306) |
| 5.6 Multiple objects | `renderer.rs` | [~] | Per-object UBO array exists (MAX_OBJECTS=64) |
| 5.7 Scene rendering | `rend3/src/scene.rs` | [ ] | Transform hierarchy + traversal (000 T-307) |
| 5.8 Animations | `rend3/src/animation.rs` | [ ] | glTF skeletal animation (future) |

## Ch.6-8 — Subsystems, Tooling, Mobile

| Chapter | Our Status | Notes |
|---------|------------|-------|
| 6 Subsystems (Audio, Physics) | Deferred | Future crate additions |
| 7 Tooling (CI/CD, Debugging) | [ ] per 000 T-504 | GitHub Actions, RenderDoc |
| 8 Mobile | Deferred | Future target |

## Ch.9 — Advanced Topics

| Topic | Our File(s) | Status | Notes |
|-------|-------------|--------|-------|
| Forward+ rendering | `shaders/`, `renderer.rs` | [ ] | 000 T-309 |
| Frustum culling | `rend3/src/culling.rs` | [ ] | 000 T-310 |
| Mipmaps & LOD | `renderer.rs` | [ ] | 000 T-311 |
| Push constants per object | `shaders/`, `renderer.rs` | [ ] | 000 T-302 |
| Descriptor indexing | `renderer.rs` | [ ] | Future optimization |
| glTF animation | `rend3/src/animation.rs` | [ ] | Future |
| Synchronization & streaming | `renderer.rs` | [ ] | Future optimization |
