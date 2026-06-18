# Implementation Plan: Rollback Netcoded Game Patterns

**Date**: 2026-06-17 | **Spec**: [spec.md](spec.md)
**Roadmap alignment**: Phases 2 + 4 of [000-master-roadmap](../000-master-roadmap/plan.md)

## Phase 1: Input & Simulation (Extreme Bevy Part 1)

| ID | Task | File(s) | Depends | Guide |
|----|------|---------|---------|-------|
| T-201 | Bitmask input encoding: `INPUT_UP/DOWN/LEFT/RIGHT/FIRE` constants, `direction()` helper, `fire()` helper | `rollback-net/src/input.rs` [NEW] | — | ExtrBevy pt1 |
| T-202 | Deterministic `advance_frame`: integrate ecs-core World + Snapshot, remove placeholder | `rollback-net/src/simulation.rs` | T-001 (restore_snapshot) | ExtrBevy pt1 |
| T-203 | ReadInputs/GgrsSchedule pattern: schedule separation, `LocalInputs<Config>`, `PlayerInputs<Config>` | `rollback-net/src/schedule.rs` [NEW] | T-202 | ExtrBevy pt1 |
| T-204 | `add_rollback()` extension trait: `RollbackIdProvider`, `Rollback` marker component | `rollback-net/src/rollback.rs` [NEW] | T-202 | ExtrBevy pt3 |
| T-209 | CLI args: `--synctest`, `--input-delay` via clap | `engine-core/src/args.rs` [NEW] | — | ExtrBevy pt3.5 |

## Phase 2: Synctest & Desync Detection (Extreme Bevy Part 3.5)

| ID | Task | File(s) | Depends | Guide |
|----|------|---------|---------|-------|
| T-206 | Synctest session: `SessionBuilder::start_synctest_session()`, all players = Local | `rollback-net/src/simulation.rs` | T-202 | ExtrBevy pt3.5 |
| T-205 | Component registration: `rollback_component_with_clone::<T>()`, `rollback_component_with_copy::<T>()` | `rollback-net/src/registry.rs` [NEW] | T-204 | ExtrBevy pt3.5 |
| T-207 | Checksum: `checksum_hasher()` (stable across Rust versions), `checksum_component::<T>()`, `checksum_transform()` example | `rollback-net/src/checksum.rs` [NEW] | T-205 | ExtrBevy pt3.5 |
| T-208 | Desync detection: `DesyncDetection::On { interval }`, `GgrsEvent::DesyncDetected`, event handler system | `rollback-net/src/simulation.rs` | T-207 | ExtrBevy pt3.5 |

## Phase 3: P2P Networking (Extreme Bevy Part 1)

| ID | Task | File(s) | Depends | Guide |
|----|------|---------|---------|-------|
| T-401 | Transport abstraction: `Transport` trait, WebRTC via `matchbox_socket` (wasm), UDP socket (native) | `rollback-net/src/transport.rs` [NEW] | T-202 | ExtrBevy pt1 |
| T-402 | SessionBuilder: `with_num_players()`, `with_input_delay()`, `add_player()`, `start_p2p_session()` | `rollback-net/src/session.rs` [NEW] | T-206 | ExtrBevy pt1 |
| T-403 | P2P session: integrate Transport + SessionBuilder, input exchange, frame sync | `rollback-net/src/session.rs` | T-401, T-402 | ExtrBevy pt1 |

## Phase 4: Game Systems (Extreme Bevy Parts 2-6)

| ID | Task | File(s) | Depends | Guide |
|----|------|---------|---------|-------|
| T-404 | Camera follow: snap to local player (non-rollback system) | `engine-core/src/systems.rs` [NEW] | — | ExtrBevy pt2 |
| T-405 | Combat: bullets (spawn, move, direction), collision detection, kill/despawn | `engine-core/src/systems.rs` | T-204 | ExtrBevy pt3 |
| T-406 | Scoring + respawn: score tracking, player respawn after delay, round management | `engine-core/src/systems.rs` | T-405 | ExtrBevy pt4 |
| T-407 | Deterministic RNG: seeded PRNG for procedural generation | `rollback-net/src/rng.rs` [NEW] | T-202 | ExtrBevy pt5 |
| T-408 | Sprite animation: animation state machine in rollback schedule | `engine-core/src/animation.rs` [NEW] | T-204 | ExtrBevy pt6 |

## Dependency Chain

```
T-001 (restore_snapshot, 000) ──► T-202 (det advance_frame)
                                     │
                                     ├──► T-203 (schedule pattern)
                                     ├──► T-204 (add_rollback)
                                     │       │
                                     │       ├──► T-205 (component reg) ──► T-207 (checksums) ──► T-208 (desync)
                                     │       └──► T-405 (bullets) ──► T-406 (scoring)
                                     │
                                     └──► T-401 (transport) ──► T-403 (p2p session)
                                                                       │
                                                                       └──► T-501 (integration, 000)
```
