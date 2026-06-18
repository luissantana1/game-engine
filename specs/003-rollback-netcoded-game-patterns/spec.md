# Feature Specification: Rollback Netcoded Game Patterns

**Feature Branch**: `003-rollback-netcoded-game-patterns`
**Created**: 2026-06-17
**Status**: Draft

**Roadmap alignment**: This spec covers **Phase 2 + Phase 4** of the [master roadmap](../000-master-roadmap/spec.md).
It adapts the [Extreme Bevy](https://johanhelsing.studio/posts/extreme-bevy) series (GGRS rollback + Matchbox p2p) into our `rollback-net` and `ecs-core` crates.

## User Scenarios

### User Story — Rollback Game Patterns (Priority: P1)

As a game developer, I want to build a deterministic multiplayer game with rollback netcode so that players experience responsive gameplay even with latency.

**Acceptance Scenarios**:
1. **Given** two local players in synctest mode, **When** the simulation runs, **Then** no desyncs are detected after 1000 frames
2. **Given** two peers connected over localhost, **When** one peer moves, **Then** the other peer sees the movement within the input delay window
3. **Given** a rollback correction, **When** the simulation re-simulates from a saved state, **Then** the final state matches across peers

## Requirements

- **FR-001**: Input MUST be encoded as a bitmask `u8` with predefined bit positions
- **FR-002**: The game simulation MUST be deterministic (identical inputs → identical state)
- **FR-003**: Components that affect gameplay MUST be registered for rollback
- **FR-004**: Entities that participate in rollback MUST be marked with `add_rollback()`
- **FR-005**: The engine MUST support synctest sessions (local-only, simulated rollback)
- **FR-006**: The engine MUST compute state checksums and detect desyncs
- **FR-007**: The engine MAY support WebRTC p2p connections for browser builds
- **FR-008**: System ordering in the rollback schedule MUST be explicit (`.after()`, `.before()`)

## External References

[Extreme Bevy series](https://johanhelsing.studio/posts/extreme-bevy) — the primary reference. All 6+ parts:
- **Part 1**: Box moving game — Bevy setup, wasm, Matchbox, GGRS input/session
- **Part 2**: Camera and background — camera follow, grid, map boundaries
- **Part 3**: Adding violence — bullets, collision, system ordering
- **Part 3.5**: Detecting desyncs — synctest sessions, checksums, the component registration bug
- **Part 4**: Keeping score — scoring, respawn, UI
- **Part 5**: Procedural generation — deterministic RNG, map generation
- **Part 6**: Sprite animations — animation state machines in rollback

## Key Differences (Bevy → Our ECS)

| Bevy Concept | Our Equivalent |
|-------------|----------------|
| `App::new().add_plugins(…)` | `Engine::new(config)` |
| `Res<PlayerInputs<Config>>` | `PlayerInputs` resource in schedule |
| `Commands::spawn(…).add_rollback()` | `World::spawn()` + rollback ID |
| `GgrsPlugin` | `rollback-net` session integration |
| `RollbackComponent::with_clone` | `Component: Clone` trait bound |
| `SystemStage::GgrsSchedule` | Explicit schedule ordering in main loop |

## Key Decisions

1. **Bitmask input** over complex input structs (smaller, deterministic, GGRS-compatible)
2. **Synctest-first development** — validate determinism locally before testing p2p
3. **Register ALL entity components for rollback** — not just gameplay ones (prevent invisible entities on rollback restore)
4. **Explicit `.after()`/`.before()` ordering** — not `.chain()` (spot hidden dependencies)
