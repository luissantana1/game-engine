---

description: "Task list for Rollback Netcode Engine feature implementation"

---

# Tasks: Rollback Netcode Engine

**Input**: Design documents from `specs/001-rollback-netcode-engine/`

**Last updated**: 2026-12-13 — Checkboxes reconciled against the code (previous: 2026-06-17). See [master roadmap](../000-master-roadmap/tasks.md) for consolidated view across all specs.

**Prerequisites**: plan.md (required), spec.md (required for user stories), research.md, data-model.md, contracts/

**Tests**: Tests are MANDATORY per the project constitution. Every user story MUST include tests before implementation. Unit tests, integration tests, and property-based tests MUST be included where applicable. Benchmarks MUST accompany performance-sensitive code paths.

**Organization**: Tasks are grouped by user story to enable independent implementation and testing of each story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (e.g., US1, US2, US3)
- Include exact file paths in descriptions

## Path Conventions

- **Multi-crate workspace**: `crates/<crate-name>/src/` at repository root
- Tests in `tests/` at repository root

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Project initialization and basic structure

- [x] T001 Create Cargo workspace at root `Cargo.toml` with virtual manifest
- [x] T002 Create crate directories and `Cargo.toml` files for rend3, rollback-net, ecs-core, asset-pipe, mod-loader, engine-core in `crates/`
- [x] T003 [P] Configure Rust toolchain settings in `rust-toolchain.toml` (edition 2024)
- [x] T004 [P] Configure `rustfmt.toml` and `.cargo/config.toml` for consistent formatting

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Core infrastructure that MUST be complete before ANY user story can be implemented

**⚠️ CRITICAL**: No user story work can begin until this phase is complete

- [x] T005 Define `EntityId` (u64), `Component` trait, and `ArchetypeId` in `crates/ecs-core/src/lib.rs`
- [x] T006 Implement `World` struct with `spawn`, `despawn`, `query` methods in `crates/ecs-core/src/world.rs`
- [x] T007 Implement `WorldSnapshot` with save/restore for rollback in `crates/ecs-core/src/snapshot.rs`
- [x] T008 [P] Define `RenderError`, `NetError`, `EcsError`, `AssetError`, `ModError` with `thiserror` across `crates/*/src/error.rs`
- [x] T009 [P] Configure `tracing` subscriber in `crates/engine-core/src/lib.rs` for structured logging
- [x] T010 Wire workspace dependency graph (rend3 → ecs-core, rollback-net → ecs-core, asset-pipe → mod-loader, engine-core → all) in root `Cargo.toml`

**Checkpoint**: Foundation ready - user story implementation can now begin in parallel

---

## Phase 3: User Story 1 - Core 3D Engine Rendering (Priority: P1) 🎯 MVP

**Goal**: A developer can create and view 3D scenes with meshes, lighting, and materials.

**Independent Test**: Run a minimal scene with a single 3D object under a light source and see it rendered correctly on screen.

### Tests for User Story 1 (MANDATORY - per constitution testing standards) ⚠️

> **NOTE: Write these tests FIRST, ensure they FAIL before implementation**

- [x] T011 [P] [US1] Contract test for `Renderer::create_renderer` and `render_frame` in `tests/contract/test_rendering.rs`
  (2026-12-13: exists as `crates/rend3/tests/rendering_contract.rs`)
- [x] T012 [P] [US1] Integration test for rendering a lit cube mesh in `tests/integration/test_render_scene.rs`
  (2026-12-13: exists as `test_render_lit_cube` in `crates/rend3/tests/rendering_integration.rs`; `#[ignore]` because it needs a Vulkan display)

### Implementation for User Story 1

- [x] T013 [P] [US1] Create `Renderer` struct and `RenderConfig` initialization in `crates/rend3/src/lib.rs`
- [x] T014 [P] [US1] Implement `Mesh` creation and GPU buffer upload in `crates/rend3/src/mesh.rs`
  (2026-12-13: done via master T-101/T-102 (dynamic `upload_mesh`))
- [x] T015 [P] [US1] Implement `Camera` params and `Light` types in `crates/rend3/src/camera.rs` and `crates/rend3/src/light.rs`
  (2026-12-13: done via master T-104/T-303)
- [x] T016 [US1] Implement `Scene` struct and `render_frame` with draw call dispatch in `crates/rend3/src/renderer.rs`
  (2026-12-13: done via master T-103/T-106)
- [x] T017 [US1] Implement GLTF 2.0 mesh loading in `crates/rend3/src/gltf_loader.rs`
  (2026-12-13: done via master T-107; skeleton + animation loading too)
- [x] T018 [US1] Add `rend3-example` binary showing a rotating lit cube in `crates/rend3/examples/rend3-example.rs`

**Checkpoint**: At this point, User Story 1 should be fully functional and testable independently

---

## Phase 4: User Story 2 - Rollback Netcode Multiplayer (Priority: P2)

**Goal**: Two players can play a multiplayer game with rollback netcode that feels responsive even with latency.

**Independent Test**: Two instances of the same game running with simulated latency synchronize state after a rollback correction and continue without desync.

### Tests for User Story 2 (MANDATORY - per constitution testing standards) ⚠️

- [ ] T019 [P] [US2] Contract test for `NetSession` creation and peer registration in `tests/contract/test_netcode.rs`
  (2026-12-13: no contract test file; session creation and `SessionFull` are covered only by unit tests in `crates/rollback-net/src/simulation.rs`)
- [ ] T020 [P] [US2] Integration test for two-peer state sync with rollback in `tests/integration/test_rollback_sync.rs`
  (2026-12-13: not started. No two-peer test of the GGRS P2P path exists)
- [x] T021 [P] [US2] Property-based test for state serialization round-trip in `tests/proptest/test_state_serialization.rs`
  (2026-12-13: `crates/ecs-core/tests/world_model.rs` (proptest: random world operations including snapshot/restore against a model))

### Implementation for User Story 2

- [x] T022 [P] [US2] Create `NetSession` struct and `SessionConfig` in `crates/rollback-net/src/lib.rs`
- [x] T023 [P] [US2] Implement `Peer` and `PeerInfo` types with connection state in `crates/rollback-net/src/peer.rs`
- [x] T024 [P] [US2] Implement frame input buffer with delay queue in `crates/rollback-net/src/input_buffer.rs`
- [x] T025 [US2] Implement state history ring buffer with save/load in `crates/rollback-net/src/state_history.rs` (depends on T007)
  (2026-12-13: superseded. `state_history.rs` removed with the hand-written rollback; GGRS keeps the saved states.)
- [x] T026 [US2] Implement `advance_frame` with rollback correction logic in `crates/rollback-net/src/simulation.rs`
  (2026-12-13: superseded. Rollback correction is provided by GGRS (`ggrs_session.rs`); `GameSession` is a local/sync-test session)
  - **2026-12-13 decision:** the hand-written rollback in `GameSession` (`rollback_to`, `restore_state`, `InputBuffer`, `state_history.rs` from T024/T025) was removed. It replayed its own predicted inputs and could not apply corrected ones. Rollback is provided only by GGRS (`ggrs_session.rs`). `GameSession` is now a local/sync-test session: its sync test re-simulates every `interval`-th frame and compares checksums.
- [x] T027 [US2] Add `rollback-test` binary for two-terminal testing in `crates/rollback-net/examples/rollback-test.rs`

**Checkpoint**: At this point, User Stories 1 AND 2 should both work independently

---

## Phase 5: User Story 3 - Easy Modding System (Priority: P3)

**Goal**: A modder can drop a replacement 3D model into a mod folder and see it appear in-game without recompilation.

**Independent Test**: A modder places a replacement asset file in the mods directory and the game loads the modded asset on the next scene load.

### Tests for User Story 3 (MANDATORY - per constitution testing standards) ⚠️

- [x] T028 [P] [US3] Contract test for `ModManifest` JSON parsing in `tests/contract/test_mod_loader.rs`
  (2026-12-13: exists as `crates/mod-loader/tests/mod_manifest_contract.rs`)
- [x] T029 [P] [US3] Integration test for asset overlay resolution with priority in `tests/integration/test_asset_overlay.rs`
  (2026-12-13: exists as `crates/asset-pipe/tests/asset_overlay_integration.rs`)

### Implementation for User Story 3

- [x] T030 [P] [US3] Implement `ModManifest` deserialization from `mod.json` in `crates/mod-loader/src/manifest.rs`
- [x] T031 [P] [US3] Implement `AssetOverlay` with priority sorting in `crates/mod-loader/src/overlay.rs`
- [x] T032 [P] [US3] Implement `resolve_asset` with fallback chain in `crates/mod-loader/src/resolver.rs`
- [x] T033 [US3] Implement `AssetServer` with base path and mod overlay registration in `crates/asset-pipe/src/lib.rs` (depends on T030-T032)
- [x] T034 [US3] Implement mesh and texture loading from file in `crates/asset-pipe/src/loader.rs`
  (2026-12-13: done via master T-002 (`AssetServer::load_mesh` parses glTF, `load_texture` decodes images))
- [x] T035 [US3] Implement `reload_overlay` for hot-reload support in `crates/asset-pipe/src/reload.rs`

**Checkpoint**: All user stories should now be independently functional

---

## Phase 6: Polish & Cross-Cutting Concerns

**Purpose**: Improvements that affect multiple user stories

- [x] T036 [P] Write Rustdoc documentation for all public API items across `crates/*/src/`
- [x] T037 Code cleanup: remove dead code, ensure clippy-clean across workspace
- [x] T038 Set up benchmark suite with `criterion` in `benches/` for hot paths (rendering, ECS queries, netcode serialization)
- [x] T039 [P] Add unit tests for edge cases (empty scenes, disconnected peers, invalid mod manifests) in `tests/unit/`
- [x] T040 Run `quickstart.md` validation scenarios end-to-end and fix any failures

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: No dependencies - can start immediately
- **Foundational (Phase 2)**: Depends on Setup completion - BLOCKS all user stories
- **User Stories (Phase 3-5)**: All depend on Foundational phase completion
  - User stories can then proceed in parallel (if staffed)
  - Or sequentially in priority order (P1 → P2 → P3)
- **Polish (Phase 6)**: Depends on all desired user stories being complete

### User Story Dependencies

- **User Story 1 (P1)**: Can start after Phase 2 - No dependencies on other stories
- **User Story 2 (P2)**: Can start after Phase 2 - Depends on ecs-core snapshot system (T007). US2's state_history (T025) explicitly depends on T007.
- **User Story 3 (P3)**: Can start after Phase 2 - No dependencies on US1 or US2. Asset pipeline operates independently.

### Within Each User Story

- Tests MUST be written and FAIL before implementation
- Models before services
- Core types before logic
- Story complete before moving to next priority

### Parallel Opportunities

- All Setup tasks marked [P] can run in parallel
- All Foundational tasks marked [P] can run in parallel
- Once Phase 2 completes, all user stories can start in parallel
- All tests for a user story marked [P] can run in parallel
- Models/core types within a story marked [P] can run in parallel

---

## Parallel Example: User Story 1

```bash
# Launch all tests for User Story 1 together:
Task: "Contract test for Renderer creation in tests/contract/test_rendering.rs"
Task: "Integration test for mesh rendering in tests/integration/test_render_scene.rs"

# Launch core types for User Story 1 together:
Task: "Create Renderer struct and RenderConfig in rend3/src/lib.rs"
Task: "Implement Mesh creation and GPU upload in rend3/src/mesh.rs"
Task: "Implement Camera params and Light types in rend3/src/camera.rs, rend3/src/light.rs"
```

## Parallel Example: User Story 2

```bash
# Launch all tests for User Story 2 together:
Task: "Contract test for NetSession in tests/contract/test_netcode.rs"
Task: "Integration test for two-peer sync in tests/integration/test_rollback_sync.rs"
Task: "Property-based test for state serialization in tests/proptest/test_state_serialization.rs"

# Launch core types for User Story 2 together:
Task: "Create NetSession and SessionConfig in rollback-net/src/lib.rs"
Task: "Implement Peer and PeerInfo in rollback-net/src/peer.rs"
Task: "Implement frame input buffer in rollback-net/src/input_buffer.rs"
```

## Parallel Example: User Story 3

```bash
# Launch all tests for User Story 3 together:
Task: "Contract test for ModManifest parsing in tests/contract/test_mod_loader.rs"
Task: "Integration test for asset overlay resolution in tests/integration/test_asset_overlay.rs"

# Launch core types for User Story 3 together:
Task: "Implement ModManifest deserialization in mod-loader/src/manifest.rs"
Task: "Implement AssetOverlay with priority sorting in mod-loader/src/overlay.rs"
Task: "Implement asset path resolution in mod-loader/src/resolver.rs"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Complete Phase 1: Setup
2. Complete Phase 2: Foundational (CRITICAL - blocks all stories)
3. Complete Phase 3: User Story 1 (rendering)
4. **STOP and VALIDATE**: Run `cargo run --example rend3-example` to see the lit cube
5. Deploy/demo if ready

### Incremental Delivery

1. Complete Setup + Foundational → Foundation ready
2. Add User Story 1 (rendering) → Test independently → Deploy/Demo (MVP!)
3. Add User Story 2 (netcode) → Test independently → Deploy/Demo
4. Add User Story 3 (modding) → Test independently → Deploy/Demo
5. Each story adds value without breaking previous stories

### Parallel Team Strategy

With multiple developers:

1. Team completes Setup + Foundational together
2. Once Foundational is done:
   - Developer A: User Story 1 (rendering)
   - Developer B: User Story 2 (netcode) - needs ecs-core from Phase 2
   - Developer C: User Story 3 (modding)
3. Stories complete and integrate independently

---

## Notes

- [P] tasks = different files, no dependencies
- [Story] label maps task to specific user story for traceability
- Each user story should be independently completable and testable
- Verify tests fail before implementing
- Commit after each task or logical group
- Stop at any checkpoint to validate story independently
- Avoid: vague tasks, same file conflicts, cross-story dependencies that break independence
