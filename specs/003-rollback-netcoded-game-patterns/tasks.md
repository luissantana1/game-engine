# Tasks: Rollback Netcoded Game Patterns

**Format**: `T-NNN [Phase] [003] Description (File) → Deps | Guide`

---

## Phase 1: Input & Simulation

- [ ] T-201 [2] [003] Bitmask input: `INPUT_UP/DOWN/LEFT/RIGHT/FIRE`, `direction()`, `fire()` helpers (`rollback-net/src/input.rs`) → — | ExtrBevy pt1
- [ ] T-202 [2] [003] Deterministic `advance_frame`: integrate ecs-core World + Snapshot (`rollback-net/src/simulation.rs`) → T-001 | ExtrBevy pt1
- [ ] T-203 [2] [003] ReadInputs/GgrsSchedule pattern: `LocalInputs<Config>`, `PlayerInputs<Config>` (`rollback-net/src/schedule.rs`) → T-202 | ExtrBevy pt1
- [ ] T-204 [2] [003] `add_rollback()`: `RollbackIdProvider`, `Rollback` marker component (`rollback-net/src/rollback.rs`) → T-202 | ExtrBevy pt3
- [ ] T-209 [2] [003] CLI args: `--synctest`, `--input-delay` via clap derive (`engine-core/src/args.rs`) → — | ExtrBevy pt3.5

## Phase 2: Synctest & Desync

- [ ] T-206 [2] [003] Synctest session: `SessionBuilder::start_synctest_session()`, all players Local (`rollback-net/src/simulation.rs`) → T-202 | ExtrBevy pt3.5
- [ ] T-205 [2] [003] Component registration: `rollback_component_with_clone::<T>()`, `with_copy()` (`rollback-net/src/registry.rs`) → T-204 | ExtrBevy pt3.5
- [ ] T-207 [2] [003] Checksum: `checksum_hasher()`, `checksum_component::<T>()`, `checksum_transform()` (`rollback-net/src/checksum.rs`) → T-205 | ExtrBevy pt3.5
- [ ] T-208 [2] [003] Desync detection: `DesyncDetection::On { interval }`, `GgrsEvent::DesyncDetected`, event handler (`rollback-net/src/simulation.rs`) → T-207 | ExtrBevy pt3.5

## Phase 3: P2P Networking

- [ ] T-401 [4] [003] Transport abstraction: `Transport` trait, WebRTC (wasm) + UDP (native) (`rollback-net/src/transport.rs`) → T-409, T-410 | ExtrBevy pt1
- [ ] T-402 [4] [003] SessionBuilder: `with_num_players()`, `with_input_delay()`, `add_player()`, `start_p2p_session()` (`rollback-net/src/session.rs`) → T-206 | ExtrBevy pt1
- [ ] T-403 [4] [003] P2P session: transport + builder integration, input exchange, frame sync (`rollback-net/src/session.rs`) → T-401, T-402 | ExtrBevy pt1

## Phase 4: Game Systems

- [ ] T-404 [4] [003] Camera follow: snap to local player (non-rollback) (`engine-core/src/systems.rs`) → — | ExtrBevy pt2
- [ ] T-405 [4] [003] Combat: bullets, collision, kill/despawn (`engine-core/src/systems.rs`) → T-204 | ExtrBevy pt3
- [ ] T-406 [4] [003] Scoring + respawn + rounds (`engine-core/src/systems.rs`) → T-405 | ExtrBevy pt4
- [ ] T-407 [4] [003] Deterministic RNG: seeded PRNG (`rollback-net/src/rng.rs`) → T-202 | ExtrBevy pt5
- [ ] T-408 [4] [003] Sprite animation: animation state machine in rollback (`engine-core/src/animation.rs`) → T-204 | ExtrBevy pt6

## Task Dependencies

```
T-001 ──► T-202 ──► T-203
                ──► T-204 ──► T-205 ──► T-207 ──► T-208
                ──► T-405 ──► T-406
                ──► T-409 ──► T-410 ──► T-401 ──► T-403
                              T-402 ──► T-403
```
