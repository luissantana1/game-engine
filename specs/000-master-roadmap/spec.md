# Master Roadmap: Unified Game Engine Implementation

**Created**: 2026-06-17
**Status**: Active
**Input**: Consolidated from `specs/001-rollback-netcode-engine`, `specs/002-simple-engine-architecture`, `specs/003-rollback-netcoded-game-patterns`

## Mission

Integrate Vulkan rendering (via vulkanalia), a basic game engine architecture (via the Building a Simple Engine guide), and rollback netcode (via Extreme Bevy/GGRS patterns) into a single working game engine. The engine is structured as a multi-crate Cargo workspace where each subsystem lives in its own crate.

## Target Architecture

```
                        ┌─────────────────────┐
                        │   engine-core main   │
                        │  (winit event loop)  │
                        └──────┬──────────┬────┘
                   ┌────────────┘          └────────────┐
              ┌────▼─────┐                         ┌────▼─────┐
              │   rend3   │                         │rollback-  │
              │ (Vulkan)  │                         │   net     │
              └────┬──────┘                         └────┬──────┘
         ┌─────────┼──────────┐                    ┌─────▼──────┐
    ┌────▼───┐ ┌──▼───┐ ┌────▼───┐           ┌────▼──────┐     │
    │ecs-core│ │asset-│ │mod-    │           │ecs-core   │     │
    │        │ │pipe  │ │loader  │           │(snapshot)  │     │
    └────────┘ └──────┘ └────────┘           └───────────┘     │
                                                ┌───────────────┘
                                                │
                                          ┌─────▼─────┐
                                          │ecs-core   │
                                          │(World)    │
                                          └───────────┘
```

## Spec Mapping

| Spec | Focus | Roadmap Phases | External Guide |
|------|-------|----------------|----------------|
| **001** | Engine foundation (workspace, ECS, basic rendering, mods) | Phase 0 + Phase 1a | vulkanalia tutorial |
| **002** | Rendering architecture (PBR, camera, models, GUI) | Phase 1b + Phase 3 | Building a Simple Engine |
| **003** | Rollback game patterns (determinism, synctest, p2p) | Phase 2 + Phase 4 | Extreme Bevy series |

## Phases Overview

```
Phase 0: FOUNDATION ────► Phase 1: RENDERING CORE ──► Phase 3: ADVANCED RENDERING ──┐
      (99% done)                (001 + 002 tasks)         (002 tasks)                 │
                                                                                      ├──► Phase 5: INTEGRATION
Phase 0 ────► Phase 2: ROLLBACK CORE ──► Phase 4: NETWORKING ────────────────────────┘
                   (003 tasks)                (003 tasks)
```

## Key Design Decisions

1. **vulkanalia** for Vulkan bindings (safe, idiomatic Rust, minimal overhead)
2. **Multi-crate workspace** with compile-time subsystem boundaries
3. **Archetype-based ECS** for cache-friendly iteration and efficient rollback snapshots
4. **GGRS-style rollback** with bitmask input, deterministic simulation, and synctest validation
5. **GLTF 2.0** as primary 3D asset format
6. **File-system overlay mods** with JSON manifests (zero-tooling modding)
7. **WebRTC** for browser p2p (Matchbox pattern), UDP for native
