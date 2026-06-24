# Consolidated Tasks: Unified Game Engine

**Format**: `T-NNN [Phase.Priority] [Spec] Description (File) → Deps | Guide`
**Status**: `[x]` done · `[~]` partial · `[ ]` not started
**Last reconciled**: 2026-06-18 (verified against `cargo test --workspace` 200/200 pass + 2 ignored GPU integration tests, zero warnings; T-309/T-403/T-404/T-501 closed)

---

## Phase 0: Foundation

- [x] T-001 [0.HIGH] [001] Implement `restore_snapshot` body (`ecs-core/src/snapshot.rs`) → — | 001 T007
- [x] T-002 [0.MEDIUM] [001] Wire actual mesh data in asset-pipe loader (`asset-pipe/src/loader.rs`) → — | 001 T034

## Phase 1: Rendering Core

### Phase 1a — Foundation Rendering (Spec 001)

- [x] T-101 [1.HIGH] [001] Dynamic mesh upload: `MeshGpuData`, `meshes: HashMap`, `upload_mesh()` (`rend3/src/renderer.rs`) → — | vulkanalia ch.4
- [x] T-102 [1.HIGH] [001] Remove hardcoded `CUBE_VERTICES`/`CUBE_INDICES` (`rend3/src/renderer.rs`) → T-101 | —
- [x] T-103 [1.HIGH] [001] Wire Scene/Renderable API into `render_frame(&Scene, &CameraParams)` (`rend3/src/renderer.rs`) → T-101 | BSE ch.1.5
- [x] T-104 [1.HIGH] [001] CameraParams: `view_matrix()`, `projection_matrix()` (`rend3/src/camera.rs`) → — | BSE ch.2.4-2.5
- [x] T-105 [1.HIGH] [001] Swapchain resize: `pub fn resize()`, handle `Resized` event (`rend3/src/renderer.rs`, `engine-core/src/main.rs`) → — | vulkanalia ch.3.4
- [x] T-106 [1.HIGH] [001] Update main.rs to use Scene + CameraParams (`engine-core/src/main.rs`) → T-103, T-104, T-105 | —
- [x] T-107 [1.MEDIUM] [001] GLTF loading (non-stub): add `gltf` dep, parse meshes (`rend3/src/gltf_loader.rs`) → T-101 | vulkanalia ch.8, BSE ch.5.4

### Phase 1b — Engine Architecture (Spec 002)

- [x] T-111 [1.MEDIUM] [002] Resource management system: `ResourceHandle<T>`, `ResourceManager` (`rend3/src/resource.rs`) → T-103 | BSE ch.1.4
- [x] T-112 [1.MEDIUM] [002] Event system: `Event`, `EventListener`, `EventSystem` (`rend3/src/event.rs`) → — | BSE ch.1.6
- [x] T-113 [1.MEDIUM] [002] Component system bridge for rendering (`rend3/src/components.rs`) → — | BSE ch.1.3

## Phase 2: Rollback Core

- [x] T-201 [2.HIGH] [003] Bitmask input: `INPUT_UP/DOWN/LEFT/RIGHT/FIRE` (`rollback-net/src/input.rs`) → — | ExtrBevy pt1
- [x] T-202 [2.HIGH] [003] Deterministic `advance_frame` using ecs-core World + Snapshot (`rollback-net/src/simulation.rs`) → T-001 | ExtrBevy pt1
- [x] T-203 [2.MEDIUM] [003] `ReadInputs`/`GgrsSchedule` pattern (`rollback-net/src/schedule.rs`) → T-202 | ExtrBevy pt1
- [x] T-204 [2.HIGH] [003] `add_rollback()` command, `RollbackIdProvider` (`rollback-net/src/rollback.rs`) → T-202 | ExtrBevy pt3
- [x] T-205 [2.HIGH] [003] Component registration: `rollback_component_with_clone/copy` (`rollback-net/src/registry.rs`) → T-204 | ExtrBevy pt3.5
- [x] T-206 [2.HIGH] [003] Synctest session: `start_synctest_session()` (`rollback-net/src/simulation.rs`) → T-202 | ExtrBevy pt3.5
- [x] T-207 [2.MEDIUM] [003] checksum_hasher + `checksum_component::<T>()` (`rollback-net/src/checksum.rs`) → T-205 | ExtrBevy pt3.5
- [x] T-208 [2.MEDIUM] [003] DesyncDetection in p2p + GGRS events (`rollback-net/src/simulation.rs`) → T-207 | ExtrBevy pt3.5
- [x] T-209 [2.MEDIUM] [003] CLI args: `--synctest`, `--input-delay` (`engine-core/src/args.rs`) → — | ExtrBevy pt3.5

## Phase 3: Advanced Rendering

- [x] T-301 [3.HIGH] [002] PBR fragment shader (ambient+diffuse+specular) (`shaders/triangle.frag`) → T-103 | BSE ch.3.2-3.5
- [x] T-302 [3.MEDIUM] [002] Push constants for material (`shaders/`, `renderer.rs`) → T-103 | BSE ch.3.3
- [x] T-303 [3.MEDIUM] [002] Multiple light types (`light.rs`, `shaders/`) → T-301 | BSE ch.3.4
- [x] T-304 [3.LOW] [002] Shadow mapping (`shaders/`, `renderer.rs`) → T-301 | BSE ch.3.7
- [x] T-305 [3.MEDIUM] [002] Camera orbits, first-person, follow (`camera.rs`) → T-104 | BSE ch.2
- [x] T-306 [3.MEDIUM] [002] GLTF PBR materials + textures (`gltf_loader.rs`, `renderer.rs`) → T-107 | BSE ch.5.4-5.5
  (`upload_gltf_textures(renderer, instance, &GltfScene)` in `gltf_loader.rs` bridges `TextureData` → `TextureHandle`; 2 tests)
- [x] T-307 [3.MEDIUM] [002] Scene graph with transform hierarchy (`rend3/src/scene.rs`) → T-103 | BSE ch.5.3, 5.7
- [x] T-308 [3.LOW] [002] ImGui integration (`rend3/src/gui.rs`) → — | BSE ch.4
- [x] T-309 [3.LOW] [002] Forward+ rendering (`shaders/`, `renderer.rs`) → T-301 | BSE ch.9
  (tile-based light culling compute shader `light_cull.comp`; storage buffers for per-tile light indices/counts; fragment shader reads tile list; 1 new integration test)
- [x] T-310 [3.LOW] [002] Frustum culling (`rend3/src/culling.rs`) → T-307 | BSE ch.9
- [x] T-311 [3.LOW] [002] Mipmap generation (`renderer.rs`) → — | BSE ch.9, vulkanalia ch.9

## Phase 4: Networking & State

### Spec 003 — Rollback Game Patterns

- [~] T-401 [4.HIGH] [003] WebRTC signaling + UDP socket layer (`rollback-net/src/transport.rs`) → T-409, T-410 | ExtrBevy pt1
  (partial: UDP `Transport` trait + `UdpTransport` done; WebRTC/`matchbox_socket` variant not started)
- [x] T-402 [4.HIGH] [003] SessionBuilder: num_players, input_delay (`rollback-net/src/simulation.rs`) → T-206 | ExtrBevy pt1
  (`SessionBuilder` struct + `with_num_players`/`with_input_delay`/`with_rollback_window`/`with_desync_detection`/`with_schedule`/`with_registry`/`start_synctest_session`; 7 unit tests; used in engine-core main.rs. Implementation landed in `simulation.rs` instead of `session.rs` as the original task suggested; functionally complete.)
- [x] T-403 [4.HIGH] [003] P2P session: `start_p2p_session(channel)` (`rollback-net/src/session.rs`) → T-401, T-402 | ExtrBevy pt1
  (`GgrsGameSession::new_p2p` wraps ggrs 0.11 + matchbox_socket 0.14 `WebRtcChannel`; wired in `engine-core` via `--matchbox`)
- [x] T-404 [4.MEDIUM] [003] Camera follow (non-rollback) (`engine-core/src/systems.rs`) → T-103 | ExtrBevy pt2
  (`CameraMode::Follow` now tracks `target_entity` position; `camera_follow_system` updates target each frame)

### Spec 004 — Network Transport Layer
- [x] T-409 [4.HIGH] [004] `Transport` trait: `send_to()`, `recv_from()`, `local_addr()`, `set_read_timeout()` (`rollback-net/src/transport.rs`) → — | std::net docs
- [x] T-410 [4.HIGH] [004] `UdpTransport`: `std::net::UdpSocket` impl + bincode serde helpers (`rollback-net/src/transport.rs`) → T-409 | bincode docs
- [x] T-411 [4.HIGH] [004] `Packet` enum: `JoinRequest/Accept/InputFrame/Checksum/Ping/Pong/Disconnect` (`rollback-net/src/transport.rs`) → T-409 | —
- [x] T-412 [4.HIGH] [004] `ClientSession`: connection state machine + send/recv/ping/disconnect (`rollback-net/src/client.rs`) → T-410, T-411 | —
- [x] T-413 [4.MEDIUM] [004] `NetClient` integration in engine-core (`engine-core/src/net/client.rs`) → T-412 | —
- [x] T-414 [4.MEDIUM] [004] `server/` crate scaffold: Cargo.toml, workspace member (`crates/server/`) → — | —
- [x] T-415 [4.HIGH] [004] `GameServer`: listen UDP, accept/reject joins, manage sessions (`crates/server/src/server.rs`) → T-410, T-411 | —
- [x] T-416 [4.MEDIUM] [004] `MatchSession`: relay inputs, detect disconnects (`crates/server/src/session.rs`) → T-415 | —

## Phase 5: Integration

- [x] T-501 [5.HIGH] [ALL] Wire rollback → ECS → rend3 in engine-core (`engine-core/src/main.rs`) → T-103, T-106, T-202, T-301, T-403 | All specs
  (GameSession + GgrsGameSession drive ECS components; game systems update Transform/MoveDir/Velocity; `world_to_renderables_system` rebuilds `RenderQueue`; camera follows local player; fixed 60 Hz timestep; `--synctest`, offline, and `--matchbox` P2P paths wired)
- [x] T-502 [5.MEDIUM] [ALL] Mod-loaded assets with rollback entities (`engine-core/src/`) → T-501 | 001 US3
  (`mod_loading::scan_mod_dir` parses mod manifests from a directory; `mod_entities::spawn_mod_entities` spawns Transform + MeshRef entities into the rollback world; wired into `App::resumed` via `--mod-dir <path>`; 18 unit tests; mod assets are rollback-aware because Transform + MeshRef are registered components; fail-soft on bad mod dir)
- [x] T-503 [5.MEDIUM] [ALL] Full CLI: `--synctest`, `--input-delay`, `--mod-dir`, `--port`, `--connect` (`engine-core/src/args.rs`) → T-501 | ExtrBevy pt3.5
- [ ] T-504 [5.MEDIUM] [ALL] CI/CD: GitHub Actions, wasm build (`.github/workflows/`) → T-501 | BSE ch.7
- [ ] T-505 [5.LOW] [ALL] Rustdoc for all public APIs → T-501 | —
- [ ] T-506 [5.LOW] [ALL] Release packaging → T-504 | BSE ch.7.6
- [ ] T-507 [5.LOW] [ALL] Performance benchmarks (criterion) (`benches/`) → T-501 | —

## Task Dependency Legend

```
T-001 ──► T-202 ──► T-204 ──► T-205 ──► T-207
            T-202 ──► T-401 ──► T-403
T-101 ──► T-103 ──► T-301 ──► T-303, T-304
           T-103 ──► T-307 ──► T-310
T-104 ──► T-305
T-107 ──► T-306
T-409 ──► T-410 ──► T-411
                      ├──► T-412 ──► T-413
                      └──► T-415 ──► T-416
                                ┌──────────┐
T-103 ──► T-106 ───────────────┤          │
T-202 ──► T-403 ───────────────┤  T-501   │
T-301 ────────────────────────►│          │
                                └──────────┘
```
