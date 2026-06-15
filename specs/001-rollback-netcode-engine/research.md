# Research: Rollback Netcode Engine

## Key Decisions

### Graphics: vulkalania

- **Decision**: vulkalania crate as the rendering foundation
- **Rationale**: Provides safe, idiomatic Rust bindings over Vulkan with
  minimal overhead. vulkalania abstracts Vulkan's verbose boilerplate while
  retaining explicit control over GPU resource management — critical for the
  16.67ms frame budget. Its architecture aligns with Vulkan's explicit
  design, making it suitable for a high-performance game engine.
- **Alternatives considered**: wgpu (higher-level, more portable to WebGPU
  but less control over memory/command buffers), raw vulkano (more verbose),
  gfx-hal (less maintained).

### Engine Architecture: Multi-crate workspace

- **Decision**: Each subsystem is a separate Cargo crate in a workspace
- **Rationale**: Enforces compile-time crate boundaries, prevents circular
  dependencies, enables independent testing and benchmarking of subsystems,
  and allows selective recompilation during development. Matches the
  constitution's Modular Architecture principle.
- **Alternatives considered**: Single monolithic crate (simpler initially but
  violates modularity principle, hard to scale), Cargo features in one crate
  (weaker isolation, all code visible to all subsystems).

### Rollback Netcode: Deterministic lockstep with state save/load

- **Decision**: Peer-to-peer rollback where each peer saves snapshots of game
  state each frame, runs local input immediately, and corrects when remote
  input arrives via replay from the last confirmed state
- **Rationale**: GGPO-style rollback is the gold standard for competitive
  multiplayer games. The ECS architecture makes state snapshots efficient
  (archetype rows can be cloned). Deterministic update loop ensures all peers
  reach identical states given identical inputs.
- **Alternatives considered**: Client-server with server authority (adds a
  central point of failure and server cost), delay-based netcode (visible
  input lag on high latency), input-only rollback (less robust against
  desync).

### Mod System: File-system overlay with manifest

- **Decision**: Mods are directories under a `mods/` folder, each with a
  `mod.json` manifest. The asset pipeline checks the overlay in priority
  order before falling back to base game assets.
- **Rationale**: Zero-tooling modding — drop a folder and play. JSON
  manifests are human-editable. The overlay pattern is proven by games like
  Minecraft and RimWorld. No scripting in v1 keeps the API surface small and
  safe (no sandboxing needed).
- **Alternatives considered**: ZIP archives (requires zipping/unzipping, less
  discoverable), Lua scripting (requires sandboxing, significantly more
  complex), database-backed mod registry (over-engineered for v1).

### ECS: Archetype-based storage

- **Decision**: Archetype-based ECS (similar to Bevy ECS or unity ECS)
- **Rationale**: Cache-friendly contiguous storage for components, zero-cost
  query iteration, efficient state serialization for rollback snapshots via
  archetype row cloning.
- **Alternatives considered**: Sparse-set ECS (better for add/remove but
  worse cache behavior — game engines query more than they mutate), naive
  HashMap<Entity, Vec<Box<dyn Any>>> (pointer chasing, poor cache
  performance, unacceptable for 60 FPS).

### Asset Pipeline: GLTF with optional pre-processing

- **Decision**: GLTF 2.0 as the primary 3D asset format with optional
  engine-specific binary pre-processing for faster loading
- **Rationale**: GLTF is the industry standard, well-documented, supported
  by all major DCC tools (Blender, Maya, 3ds Max). The Rust ecosystem has
  mature GLTF parsers. Pre-processed format can bake materials and optimize
  mesh data for the target GPU.
- **Alternatives considered**: Custom binary format (proprietary, tooling
  burden), OBJ/PLY (too limited for production), FBX (binary, no Rust parser).
