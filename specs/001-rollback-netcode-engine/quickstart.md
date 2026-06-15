# Quickstart: Rollback Netcode Engine

This guide validates the feature works end-to-end. Run these scenarios after
implementation to confirm the engine is functional.

## Prerequisites

- Rust toolchain (edition 2024)
- Vulkan SDK (for vulkalania)
- Git

## Setup

```bash
# Clone and build
git clone <repo>
cd game-engine
cargo build --workspace

# Verify workspace crates compile
cargo test --workspace
```

## Validation Scenarios

### Scenario 1: Basic Rendering (US1)

**Goal**: Confirm the 3D renderer can display a mesh.

```bash
# Run the rendering test
cargo run --bin rend3-example -- --mesh assets/test/cube.gltf
```

**Expected**: A window opens showing a rotating lit cube at 60 FPS.
**Console output**: `Frame: 60 FPS, triangles: 36, draw calls: 1`

---

### Scenario 2: Rollback Netcode (US2)

**Goal**: Verify two instances sync over rollback netcode.

```bash
# Terminal 1 (host)
cargo run --bin rollback-test -- --host --port 9000

# Terminal 2 (peer, in another terminal)
cargo run --bin rollback-test -- --connect 127.0.0.1:9000 --port 9001
```

**Expected**: Both instances report synchronized frame state.
**Test**: Introduce 50ms latency; verify rollback corrections trigger without
visible stutter. Console shows `rollback corrections: N` with `desync: false`.

---

### Scenario 3: Mod Loading (US3)

**Goal**: Confirm mod assets load without recompilation.

```bash
# Create a test mod
mkdir -p mods/test-mod
echo '{"name":"test-mod","version":"1.0.0","assets":["test/cube.gltf"]}' > mods/test-mod/mod.json
cp assets/test/cube.gltf mods/test-mod/test/

# Run with mod directory
cargo run --bin rend3-example -- --mod-dir mods/test-mod --mesh test/cube.gltf
```

**Expected**: The engine loads the modded mesh. If the mod mesh differs from
the base mesh, the modded version appears in the viewport.

---

### Scenario 4: Full Integration

**Goal**: Render a scene with networked entities and modded assets.

```bash
# Terminal 1 (host with mod loaded)
cargo run --bin engine-demo -- --host --mod-dir mods/test-mod

# Terminal 2 (peer)
cargo run --bin engine-demo -- --connect 127.0.0.1:9000
```

**Expected**: Both peers render the same scene with modded assets. Input from
either peer updates the shared game state. Rollback corrections are invisible
to the user.

## Validation Commands Summary

```bash
cargo build --workspace         # Compile all crates
cargo test --workspace          # Run all tests
cargo clippy --all-targets      # Lint check
cargo bench --workspace         # Run benchmarks
```
