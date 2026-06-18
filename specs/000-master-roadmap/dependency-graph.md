# Dependency Graph

## Phase-Level Dependencies

```
Phase 0: Foundation
    No deps (can start immediately)
    ↓
Phase 1: Rendering Core
    Depends on: Phase 0
    ↓
Phase 2: Rollback Core
    Depends on: Phase 0 (ecs-core specifically)
    │
    ├──► Phase 3: Advanced Rendering
    │       Depends on: Phase 1
    │
    ├──► Phase 4: Networking & State
    │       Depends on: Phase 2
    │
    └──► Phase 5: Integration
            Depends on: Phases 1 + 2 + 3 + 4
```

## Visual DAG

```
          ┌──────────────────────────────────────────────────┐
          │                                                  │
          v                                                  │
Phase 0 ──► Phase 1 ──► Phase 3 ──────────────────────────┐ │
          │                                                │ │
          │                                                v v
          │                                           Phase 5
          │                                                ^
          v                                                │
          └──► Phase 2 ──► Phase 4 ────────────────────────┘
```

## Task-Level Dependencies

```
T-001 (restore_snapshot)
    │
    └──► T-202 (deterministic advance_frame)
            │
            ├──► T-203 (ReadInputs/GgrsSchedule)
            │
            ├──► T-204 (add_rollback)
            │       │
            │       ├──► T-205 (component registration)
            │       │       │
            │       │       └──► T-207 (checksums)
            │       │
            │       └──► T-405 (bullets + collision)
            │               │
            │               └──► T-406 (scoring + respawn)
            │
            └──► T-401 (WebRTC/UDP transport)
                    │
                    └──► T-403 (P2P session)
                            │
                            └──► T-501 (integration)

T-101 (mesh upload)
    │
    ├──► T-102 (remove hardcoded vertex data)
    │
    ├──► T-103 (Scene API)
    │       │
    │       ├──► T-106 (main.rs Scene + Camera)
    │       │
    │       ├──► T-111 (resource manager)
    │       │
    │       ├──► T-301 (PBR shader)
    │       │       │
    │       │       ├──► T-303 (multiple lights)
    │       │       ├──► T-304 (shadows)
    │       │       └──► T-309 (Forward+)
    │       │
    │       ├──► T-307 (scene graph)
    │       │       │
    │       │       └──► T-310 (frustum culling)
    │       │
    │       └──► T-501 (integration)
    │
    └──► T-107 (GLTF loading)
            │
            └──► T-306 (PBR materials + textures)

T-104 (CameraParams methods)
    │
    ├──► T-106 (main.rs update)
    │
    └──► T-305 (camera orbits/follow)
            │
            └──► T-404 (camera follow non-rollback)

All phases ──► T-501 (integration) ──► T-502..T-507
```

## Critical Path

The longest dependency chain (minimum time to Phase 5):

```
T-001 → T-202 → T-204 → T-405 → T-406
                T-204 → T-205 → T-207
T-101 → T-103 → T-106 → T-501
                T-103 → T-301
T-101 → T-107 → T-306
T-202 → T-401 → T-403 → T-501
```

**Critical path length**: ~10 sequential task groups (Phases 0→2→4→5 and 0→1→3→5 run in parallel, converge at T-501)

## Parallel Tracks

These tracks can be worked on simultaneously:

| Track A (Rendering) | Track B (Rollback) | Track C (Architecture) |
|---------------------|-------------------|----------------------|
| T-101 mesh upload | T-001 restore_snapshot | T-112 event system |
| T-102 remove hardcoded | T-201 bitmask input | T-113 component bridge |
| T-103 Scene API | T-202 det advance_frame | T-111 resource manager |
| T-104 CameraParams | T-203 schedule pattern | T-308 ImGui |
| T-105 resize | T-204 add_rollback | |
| T-106 main.rs update | T-205 component reg | |
| T-107 GLTF stub | T-206 synctest | |
| T-301 PBR shader | T-207 checksums | |
| T-305 camera modes | T-401 transport | |
| T-307 scene graph | T-403 p2p session | |
| T-306 GLTF materials | T-404 camera follow | |
| T-301→T-303 lights | T-405 bullets | |
| T-304 shadows | T-406 scoring | |

**Converge at**: T-501 (integration)
