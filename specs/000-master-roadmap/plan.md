# Unified Implementation Plan

**Branch**: `master` (cross-cutting) | **Date**: 2026-06-17
**Input**: Consolidated from specs 001, 002, 003

---

## Phase 0: Foundation (99% done)

### Current State Assessment

| Crate | Status | Details |
|-------|--------|---------|
| `ecs-core` | ✓ mostly done | World (spawn/despawn), Archetype, Snapshot save/restore stubs, EntityId |
| `rend3` | [~] partial | Two cubes with per-object UBO, hardcoded CUBE_VERTICES/CUBE_INDICES, no Scene API integration |
| `rollback-net` | [~] partial | Placeholder advance_frame (increments counter + pushes dummy state), ring buffers (InputBuffer, StateHistory), Peer types |
| `mod-loader` | ✓ done | ModManifest deserialization, AssetOverlay with priority, resolve_asset with traversal protection |
| `asset-pipe` | [~] partial | AssetServer path resolution, stub mesh/texture loading (reads bytes only) |
| `engine-core` | [~] partial | Winit loop, WASD movement on yellow cube, raw matrix passing, NO resize handling |

### Remaining 0-Tasks

| ID | Task | File | Status |
|----|------|------|--------|
| T-001 | Implement `restore_snapshot` body in ecs-core | `crates/ecs-core/src/snapshot.rs` | [ ] |
| T-002 | Wire actual mesh data in asset-pipe (not just byte reads) | `crates/asset-pipe/src/loader.rs` | [ ] |

---

## Phase 1: Rendering Core

**Blocked by**: Nothing (can start immediately)
**Blocks**: Phase 3, Phase 5
**Specs**: 001 (Phase 1a tasks) + 002 (Phase 1b tasks)
**External refs**: vulkanalia ch.3-8 | BSE ch.1 Architecture + ch.2 Camera + ch.5 Pipeline

### Phase 1a — Foundation Rendering (Spec 001)

| ID | Task | File(s) | Depends | Guide |
|----|------|---------|---------|-------|
| T-101 | Dynamic mesh upload: `MeshGpuData`, `upload_mesh()` | `renderer.rs`, `mesh.rs` | — | vulkanalia ch.4 VB/IB |
| T-102 | Remove hardcoded CUBE_VERTICES/CUBE_INDICES | `renderer.rs` | T-101 | — |
| T-103 | Wire Scene/Renderable API into `render_frame` | `renderer.rs`, `lib.rs` | T-101 | BSE ch.1.5 |
| T-104 | CameraParams: `view_matrix()`, `projection_matrix()` | `camera.rs` | — | BSE ch.2.4-2.5 |
| T-105 | Swapchain resize: `resize()`, handle Resized event | `renderer.rs`, `main.rs` | — | vulkanalia ch.3.4 |
| T-106 | Update main.rs to use Scene + CameraParams | `main.rs` | T-103, T-104, T-105 | — |
| T-107 | GLTF loading (non-stub) | `gltf_loader.rs` | T-101 | vulkanalia ch.8, BSE ch.5.4 |

### Phase 1b — Engine Architecture (Spec 002)

| ID | Task | File(s) | Depends | Guide |
|----|------|---------|---------|-------|
| T-111 | Resource management system: `ResourceHandle`, `ResourceManager` | `rend3/src/resource.rs` | T-103 | BSE ch.1.4 |
| T-112 | Event system: `Event`, `EventListener`, `EventSystem` | `rend3/src/event.rs` | — | BSE ch.1.6 |
| T-113 | Component system bridge (ecs-core components for rendering) | `rend3/src/components.rs` | — | BSE ch.1.3 |

---

## Phase 2: Rollback Core

**Blocked by**: Phase 0 (needs ecs-core World + Snapshot)
**Blocks**: Phase 4, Phase 5
**Spec**: 003
**External refs**: Extreme Bevy part 1, part 3.5

| ID | Task | File(s) | Depends | Guide |
|----|------|---------|---------|-------|
| T-201 | Bitmask input encoding: `INPUT_UP/DOWN/LEFT/RIGHT/FIRE` | `rollback-net/src/input.rs` | — | Extr Bevy pt 1 |
| T-202 | Deterministic `advance_frame` using ecs-core World | `rollback-net/src/simulation.rs` | T-001 | Extr Bevy pt 1 |
| T-203 | `ReadInputs` / `GgrsSchedule` schedule pattern | `rollback-net/src/schedule.rs` | T-202 | Extr Bevy pt 1 |
| T-204 | `add_rollback()` entity command, `RollbackIdProvider` | `rollback-net/src/rollback.rs` | T-202 | Extr Bevy pt 3 |
| T-205 | Component registration: `rollback_component_with_clone/copy` | `rollback-net/src/registry.rs` | T-204 | Extr Bevy pt 3.5 |
| T-206 | Synctest session mode: `start_synctest_session()` | `rollback-net/src/simulation.rs` | T-202 | Extr Bevy pt 3.5 |
| T-207 | checksum_hasher + `checksum_component::<T>()` | `rollback-net/src/checksum.rs` | T-205 | Extr Bevy pt 3.5 |
| T-208 | DesyncDetection in p2p sessions + GGRS event handling | `rollback-net/src/simulation.rs` | T-207 | Extr Bevy pt 3.5 |
| T-209 | CLI args via clap: `--synctest`, `--input-delay` | `engine-core/src/args.rs` | — | Extr Bevy pt 3.5 |

---

## Phase 3: Advanced Rendering

**Blocked by**: Phase 1 (needs Scene API, mesh upload, camera)
**Blocks**: Phase 5
**Spec**: 002
**External refs**: BSE ch.3 Lighting & Materials, ch.5 Loading Models, ch.4 GUI, ch.9 Advanced Topics

| ID | Task | File(s) | Depends | Guide |
|----|------|---------|---------|-------|
| T-301 | PBR fragment shader (ambient + diffuse + specular) | `shaders/triangle.frag`, `.vert` | T-103 | BSE ch.3.2-3.5 |
| T-302 | Push constants for material properties | `shaders/`, `renderer.rs` | T-103 | BSE ch.3.3 |
| T-303 | Multiple light types (directional, point, spot) | `light.rs`, `shaders/` | T-301 | BSE ch.3.4 |
| T-304 | Shadow mapping (depth pass + PCF) | `shaders/`, `renderer.rs` | T-301 | BSE ch.3.7 |
| T-305 | Camera transformations (orbit, first-person, follow) | `camera.rs` | T-104 | BSE ch.2 |
| T-306 | GLTF PBR material + texture loading | `gltf_loader.rs`, `renderer.rs` | T-107 | BSE ch.5.4-5.5 |
| T-307 | Scene graph with transform hierarchy | `rend3/src/scene.rs` | T-103 | BSE ch.5.3, 5.7 |
| T-308 | ImGui integration with Vulkan | `rend3/src/gui.rs` | — | BSE ch.4 |
| T-309 | Forward+ rendering | `shaders/`, `renderer.rs` | T-301 | BSE ch.9 |
| T-310 | Frustum culling | `rend3/src/culling.rs` | T-307 | BSE ch.9 |
| T-311 | Mipmap generation | `renderer.rs` | — | BSE ch.9, vulkanalia ch.9 |

---

## Phase 4: Networking & State

**Blocked by**: Phase 2 (needs determinism, synctest, component registration)
**Blocks**: Phase 5
**Specs**: 003 + 004
**External refs**: Extreme Bevy parts 1, 2, 4, 5, 6 | std::net docs | bincode docs

### Spec 003 — Rollback Game Patterns

| ID | Task | File(s) | Depends | Guide |
|----|------|---------|---------|-------|
| T-401 | WebRTC signaling + UDP socket layer (uses T-409/T-410 transport) | `rollback-net/src/transport.rs` | T-409, T-410 | Extr Bevy pt 1 |
| T-402 | SessionBuilder: `with_num_players()`, `with_input_delay()` | `rollback-net/src/session.rs` | T-206 | Extr Bevy pt 1 |
| T-403 | P2P session: `start_p2p_session(channel)` | `rollback-net/src/session.rs` | T-401, T-402 | Extr Bevy pt 1 |
| T-404 | Camera follow (non-rollback, render-only system) | `engine-core/src/systems.rs` | T-103 | Extr Bevy pt 2 |
| T-405 | Bullet system + collision detection | `engine-core/src/systems.rs` | T-204 | Extr Bevy pt 3 |
| T-406 | Scoring + respawn + round management | `engine-core/src/systems.rs` | T-405 | Extr Bevy pt 4 |
| T-407 | Deterministic RNG for procedural generation | `rollback-net/src/rng.rs` | T-202 | Extr Bevy pt 5 |
| T-408 | Sprite animation in rollback schedule | `engine-core/src/animation.rs` | T-204 | Extr Bevy pt 6 |

### Spec 004 — Network Transport Layer

| ID | Task | File(s) | Depends | Guide |
|----|------|---------|---------|-------|
| T-409 | `Transport` trait: `send_to()`, `recv_from()`, `local_addr()`, `set_read_timeout()` | `rollback-net/src/transport.rs` | — | std::net docs |
| T-410 | `UdpTransport`: `std::net::UdpSocket` impl + bincode serde helpers | `rollback-net/src/transport.rs` | T-409 | bincode docs |
| T-411 | `Packet` enum: `JoinRequest/Accept/InputFrame/Checksum/Ping/Pong/Disconnect` | `rollback-net/src/transport.rs` | T-409 | — |
| T-412 | `ClientSession`: connection state machine + send/recv/ping/disconnect | `rollback-net/src/client.rs` | T-410, T-411 | — |
| T-413 | `NetClient` integration in engine-core | `engine-core/src/net/client.rs` | T-412 | — |
| T-414 | `server/` crate scaffold: Cargo.toml, workspace member | `crates/server/` | — | — |
| T-415 | `GameServer`: listen UDP, accept/reject joins, manage sessions | `crates/server/src/server.rs` | T-410, T-411 | — |
| T-416 | `MatchSession`: relay inputs, detect disconnects | `crates/server/src/session.rs` | T-415 | — |

---

## Phase 5: Integration

**Blocked by**: Phases 1 + 2 + 3 + 4
**Blocks**: Nothing

| ID | Task | File(s) | Depends | Guide |
|----|------|---------|---------|-------|
| T-501 | Wire rollback → ECS → rend3 data flow in engine-core | `engine-core/src/main.rs` | All phases | All specs |
| T-502 | Mod-loaded assets with rollback-aware entities | `engine-core/src/` | T-501 | 001 US3 |
| T-503 | Full CLI: `--synctest`, `--input-delay`, `--mod-dir`, `--port`, `--connect` | `engine-core/src/args.rs` | T-501 | Extr Bevy pt 3.5 |
| T-504 | Cross-platform CI/CD (GitHub Actions, wasm build) | `.github/workflows/` | T-501 | BSE ch.7 |
| T-505 | Rustdoc for all public APIs | All crates | T-501 | — |
| T-506 | Release packaging + distribution | — | T-504 | BSE ch.7.6 |
| T-507 | Performance benchmarks (criterion) | `benches/` | T-501 | — |
