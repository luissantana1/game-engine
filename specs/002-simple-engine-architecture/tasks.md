# Tasks: Simple Engine Architecture

**Format**: `T-NNN [Phase] [002] Description (File) → Deps | BSE Ref`

**Status**: reconciled 2026-12-13 against the code. The master roadmap (`../000-master-roadmap/tasks.md`) is the source of truth for status and notes.

---

## Phase 1: Engine Architecture

- [x] T-111 [1b] [002] Resource management: `ResourceHandle<T>`, `ResourceManager`, `Resource` trait (`rend3/src/resource.rs`) → T-103 | BSE ch.1.4
- [x] T-112 [1b] [002] Event system: `Event`, `EventListener`, `EventSystem` (`rend3/src/event.rs`) → — | BSE ch.1.6
- [x] T-113 [1b] [002] Component system bridge: rendering component types (`rend3/src/components.rs`) → — | BSE ch.1.3

## Phase 2: Camera System

- [x] T-104 [1a] [002] CameraParams: `view_matrix()`, `projection_matrix()` using cgmath (`rend3/src/camera.rs`) → — | BSE ch.2.4-2.5
- [x] T-305 [3] [002] Orbit camera mode (theta/phi/distance → view) (`rend3/src/camera.rs`) → T-104 | BSE ch.2
- [x] T-305b [3] [002] First-person camera (pitch/yaw → view) (`rend3/src/camera.rs`) → T-104 | BSE ch.2
- [x] T-305c [3] [002] Camera follow mode (follow target transform) (`rend3/src/camera.rs`) → T-104 | BSE ch.2

## Phase 3: Lighting & Materials

- [x] T-301 [3] [002] PBR fragment shader: ambient+diffuse+specular (GGX) (`shaders/triangle.frag`, `.vert`) → T-103 | BSE ch.3.2-3.5
- [x] T-302 [3] [002] Push constants for material properties (`shaders/`, `renderer.rs`) → T-103 | BSE ch.3.3
- [x] T-303 [3] [002] Multiple light types (Directional, Point, Spot) (`light.rs`, `shaders/`) → T-301 | BSE ch.3.4
- [x] T-304 [3] [002] Shadow mapping: depth pass + PCF (`shaders/`, `renderer.rs`) → T-301 | BSE ch.3.7

## Phase 4: Model Loading

- [x] T-107 [1a] [002] GLTF mesh parsing: add `gltf` dependency, extract vertices/indices (`rend3/src/gltf_loader.rs`) → T-101 | BSE ch.5.4
- [x] T-306 [3] [002] GLTF PBR materials + textures (`rend3/src/gltf_loader.rs`, `renderer.rs`) → T-107 | BSE ch.5.4-5.5
- [x] T-307 [3] [002] Scene graph: parent/child transforms, hierarchy traversal (`rend3/src/scene.rs`) → T-103 | BSE ch.5.3, 5.7

## Phase 5: GUI

- [x] T-308 [3] [002] ImGui: Vulkan backend + winit input + frame rendering (`rend3/src/gui.rs`) → — | BSE ch.4

## Phase 6: Advanced Topics

- [x] T-309 [3] [002] Forward+ rendering: tiled light culling (`shaders/`, `renderer.rs`) → T-301, T-303 | BSE ch.9
- [x] T-310 [3] [002] Frustum culling: visible entity computation (`rend3/src/culling.rs`) → T-307 | BSE ch.9
- [x] T-311 [3] [002] Mipmap generation for loaded textures (`renderer.rs`) → — | BSE ch.9, vulkanalia ch.9

## Task Dependencies

```
T-101 (001) ──► T-107 ──► T-306
T-103 (001) ──► T-111
T-103 (001) ──► T-301 ──► T-302
                      ──► T-303 ──► T-309
                      ──► T-304
T-103 (001) ──► T-307 ──► T-310
T-104 ──► T-305, T-305b, T-305c
```
