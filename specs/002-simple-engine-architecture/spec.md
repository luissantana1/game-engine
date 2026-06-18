# Feature Specification: Simple Engine Architecture

**Feature Branch**: `002-simple-engine-architecture`
**Created**: 2026-06-17
**Status**: Draft

**Roadmap alignment**: This spec covers **Phase 1b + Phase 3** of the [master roadmap](../000-master-roadmap/spec.md).
It integrates the [Building a Simple Engine](https://docs.vulkan.org/tutorial/latest/Building_a_Simple_Engine/introduction.html) tutorial as the architectural guide for the `rend3` crate.

## User Scenarios

### User Story — Engine Architecture (Priority: P1)

As a game developer, I want to build 3D scenes with PBR lighting, camera control, model loading, and a debug GUI so that I can create visually compelling game levels.

**Acceptance Scenarios**:
1. **Given** a GLTF model file, **When** loaded into the engine, **Then** it renders with correct PBR materials under dynamic lighting
2. **Given** a 3D scene, **When** the camera orbits around the scene, **Then** the view updates smoothly and correctly
3. **Given** a loaded scene, **When** the developer enables a debug overlay, **Then** frame statistics and entity counts are visible

## Requirements

- **FR-001**: Engine MUST support PBR lighting (ambient + diffuse + specular) with multiple light types
- **FR-002**: Engine MUST provide a configurable camera system (orbit, first-person, follow)
- **FR-003**: Engine MUST load GLTF 2.0 models with PBR materials and textures
- **FR-004**: Engine MUST manage GPU resources (meshes, textures, shaders) through a resource manager
- **FR-005**: Engine MUST provide a scene graph with transform hierarchy
- **FR-006**: Engine SHOULD support shadow mapping for directional lights
- **FR-007**: Engine MAY support an ImGui-based debug GUI

## External Reference

[Building a Simple Engine](https://docs.vulkan.org/tutorial/latest/Building_a_Simple_Engine/introduction.html) — the primary architectural guide for this spec. Key chapters:
- **Ch.1** Engine Architecture: patterns, component systems, resource management, rendering pipeline, event systems
- **Ch.2** Camera Transformations: math, implementation, Vulkan integration
- **Ch.3** Lighting & Materials: PBR, push constants, shadows
- **Ch.4** GUI: ImGui setup, Vulkan integration
- **Ch.5** Loading Models: glTF, PBR rendering, scene graph, animations
- **Ch.9** Advanced Topics: Forward+, culling, mipmaps, descriptor indexing

## Key Decisions

1. **Dynamic rendering** — use traditional render passes (matching existing codebase over BSE's vk::raii dynamic rendering, since vulkanalia uses non-RAII Vulkan objects)
2. **cgmath** for math (already in deps) — map BSE's glm types to cgmath equivalents
3. **Naga** for shader compilation (already in build.rs) — compile GLSL to SPIR-V at build time
