# Implementation Plan: Rollback Netcode Engine

**Branch**: `` | **Date**: 2026-06-14 | **Last updated**: 2026-06-17 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/001-rollback-netcode-engine/spec.md`

**Roadmap alignment**: This spec covers **Phase 0 + Phase 1a** of the [master roadmap](../000-master-roadmap/spec.md).
See also: [002-simple-engine-architecture](../002-simple-engine-architecture/) (Phase 1b + 3),
[003-rollback-netcoded-game-patterns](../003-rollback-netcoded-game-patterns/) (Phase 2 + 4).

**Note**: This template is filled in by the `/speckit.plan` command. See `.specify/templates/plan-template.md` for the execution workflow.

## Summary

Build a 3D game engine in Rust using the vulkalania crate for rendering,
with built-in rollback netcode for competitive multiplayer and an easy-to-apply
modding system that loads assets and data from external packages. The engine is
structured as a multi-crate workspace where each subsystem (rendering, netcode,
modding, ECS) lives in its own crate with well-defined public APIs.

## Technical Context

**Language/Version**: Rust edition 2024

**Primary Dependencies**: vulkalania (graphics), workspace crates for netcode,
ECS, asset pipeline, and mod loading

**Storage**: File system — asset files (.gltf/.glb models, textures), mod
packages as directories with JSON manifests, save data as serialized game states

**Testing**: cargo test (unit + integration), cargo bench (criterion/divan for
perf-critical paths), property-based testing (proptest) for netcode state
serialization

**Target Platform**: Desktop — Windows, Linux, macOS (initial)

**Project Type**: Library (game engine SDK) with CLI tool

**Performance Goals**: 60 FPS at 100,000+ visible triangles; rollback
correction completes within 1 frame (<16.67ms); hot paths pre-allocate and
minimize heap allocations

**Constraints**: Deterministic game state update loop for rollback; frame
budget of 16.67ms (60 FPS); no bare `unsafe` without documented justification;
all mod assets loadable without recompilation

**Scale/Scope**: Up to 8 simultaneous network peers; single-scene local games
first, multi-scene worlds deferred; mod scope limited to asset replacement +
config overrides (no scripting in v1)

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **Code Quality**: Rust edition 2024 with vulkalania (safe Vulkan bindings).
  All unsafe blocks will require documented safety invariants. ✓
- **Testing Standards**: Unit tests for every public function, integration
  tests for cross-crate interactions, property-based tests for netcode
  serialization. ✓
- **Consistency**: Cargo workspace with consistent `thiserror` error types,
  `tracing` for logging, `pub(crate)` for internals. ✓
- **Modularity**: Separate crates for rendering, netcode, ECS, asset pipeline,
  mod loader — dependency graph is a DAG. ✓
- **Performance**: Frame budget of 16.67ms; benchmarks for hot paths; ECS uses
  archetype-based storage for cache-friendly iteration. ✓

No violations. All gates pass.

## Project Structure

### Documentation (this feature)

```text
specs/001-rollback-netcode-engine/
├── plan.md              # This file
├── research.md          # Phase 0 output
├── data-model.md        # Phase 1 output
├── quickstart.md        # Phase 1 output
├── contracts/           # Phase 1 output
└── tasks.md             # Phase 2 output (/speckit.tasks command)
```

### Source Code (repository root)

```text
crates/
├── rend3/               # 3D rendering engine (vulkalania wrapper)
│   ├── src/
│   └── Cargo.toml
├── rollback-net/        # Rollback netcode
│   ├── src/
│   └── Cargo.toml
├── ecs-core/            # Entity-Component-System
│   ├── src/
│   └── Cargo.toml
├── asset-pipe/          # Asset loading and pipeline
│   ├── src/
│   └── Cargo.toml
├── mod-loader/          # Mod discovery and loading
│   ├── src/
│   └── Cargo.toml
└── engine-core/         # Engine main loop, orchestration
    ├── src/
    └── Cargo.toml

Cargo.toml                # Workspace root
```

**Structure Decision**: Multi-crate Cargo workspace organized by subsystem.
Each subsystem is a standalone library crate. The `engine-core` crate
orchestrates the main loop and wires subsystems together. This matches the
constitution's Modular Architecture principle (IV) — each subsystem is
independently testable and replaceable.

## Complexity Tracking

> *No constitution violations to justify. Complexity is proportional to the
> well-defined subsystem boundaries.*

| Violation | Why Needed | Simpler Alternative Rejected Because |
|-----------|------------|-------------------------------------|
| N/A | N/A | N/A |
