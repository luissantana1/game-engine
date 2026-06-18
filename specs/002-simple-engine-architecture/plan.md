# Implementation Plan: Simple Engine Architecture

**Date**: 2026-06-17 | **Spec**: [spec.md](spec.md)
**Roadmap alignment**: Phases 1b + 3 of [000-master-roadmap](../000-master-roadmap/plan.md)

## Phase 1: Engine Architecture (BSE ch.1)

| ID | Task | File(s) | Depends | BSE Ref |
|----|------|---------|---------|---------|
| T-111 | Resource management system: `ResourceHandle<T>`, `ResourceManager`, `Resource` trait | `rend3/src/resource.rs` [NEW] | T-103 (Scene API from 001) | ch.1.4 Resource Mgmt |
| T-112 | Event system: `Event` trait, `EventListener`, `EventSystem`, `DispatchEvent` | `rend3/src/event.rs` [NEW] | — | ch.1.6 Event Systems |
| T-113 | Component system bridge: rendering component types for ecs-core integration | `rend3/src/components.rs` [NEW] | — | ch.1.3 Component Systems |

## Phase 2: Camera System (BSE ch.2)

| ID | Task | File(s) | Depends | BSE Ref |
|----|------|---------|---------|---------|
| T-104 | CameraParams: `view_matrix()`, `projection_matrix()` using cgmath | `rend3/src/camera.rs` | — | ch.2.4-2.5 |
| T-305 | Orbit camera mode (theta/phi/distance → view matrix) | `rend3/src/camera.rs` | T-104 | ch.2 |
| T-305b | First-person camera mode (pitch/yaw → view matrix) | `rend3/src/camera.rs` | T-104 | ch.2 |
| T-305c | Camera follow mode (follow a target transform) | `rend3/src/camera.rs` | T-104 | ch.2 |

## Phase 3: Lighting & Materials (BSE ch.3)

| ID | Task | File(s) | Depends | BSE Ref |
|----|------|---------|---------|---------|
| T-301 | PBR fragment shader: ambient + diffuse (Lambert) + specular (GGX) | `shaders/triangle.frag`, `.vert` | T-103 | ch.3.2-3.5 |
| T-302 | Push constants: pass material properties (base_color, metallic, roughness) via push constants | `shaders/`, `renderer.rs` | T-103 | ch.3.3 |
| T-303 | Multiple light types: Directional, Point, Spot in shader + uniform | `light.rs`, `shaders/` | T-301 | ch.3.4 |
| T-304 | Shadow mapping: depth pass from light, shadow map texture, PCF filtering | `shaders/`, `renderer.rs` | T-301 | ch.3.7 |

## Phase 4: Model Loading (BSE ch.5)

| ID | Task | File(s) | Depends | BSE Ref |
|----|------|---------|---------|---------|
| T-107 | GLTF mesh parsing: add `gltf` crate dep, extract vertices/indices | `rend3/src/gltf_loader.rs` | T-101 (mesh upload from 001) | ch.5.4 |
| T-306 | GLTF PBR materials: load base_color, metallic, roughness, textures | `rend3/src/gltf_loader.rs`, `renderer.rs` | T-107 | ch.5.4-5.5 |
| T-307 | Scene graph: parent/child transforms, local→world matrix computation | `rend3/src/scene.rs` [NEW] | T-103 | ch.5.3, 5.7 |

## Phase 5: GUI (BSE ch.4)

| ID | Task | File(s) | Depends | BSE Ref |
|----|------|---------|---------|---------|
| T-308 | ImGui integration: Vulkan backend, winit input forwarding, frame rendering | `rend3/src/gui.rs` [NEW] | — | ch.4 |

## Phase 6: Advanced Topics (BSE ch.9)

| ID | Task | File(s) | Depends | BSE Ref |
|----|------|---------|---------|---------|
| T-309 | Forward+ rendering: tile-based light culling compute shader | `shaders/`, `renderer.rs` | T-301, T-303 | ch.9 |
| T-310 | Frustum culling: compute visible entities per frame | `rend3/src/culling.rs` [NEW] | T-307 | ch.9 |
| T-311 | Mipmap generation: automatic mip chain for loaded textures | `renderer.rs` | — | ch.9, vulkanalia ch.9 |

## Dependency Chain

```
T-111 (resource mgmt) ──► needs T-103 (Scene API from 001)
T-112 (events) ──► standalone
T-113 (components) ──► standalone
T-104 (CameraParams) ──► standalone
    └──► T-305 (camera modes)
T-101 (mesh upload, 001) ──► T-107 (GLTF parsing)
    └──► T-306 (PBR materials)
T-103 (Scene API, 001) ──► T-301 (PBR shader)
    │                     ├──► T-302 (push constants)
    │                     ├──► T-303 (multiple lights)
    │                     └──► T-304 (shadows)
    └──► T-307 (scene graph) ──► T-310 (culling)
```
