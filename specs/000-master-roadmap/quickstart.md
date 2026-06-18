# Quickstart: Zero to Running

## Prerequisites

- Rust toolchain (edition 2024)
- Vulkan SDK (for vulkalania)
- Git

## Step 1: Foundation Check

```bash
cargo check --workspace
# Expected: all crates compile without errors

cargo test --workspace
# Expected: all tests pass
```

## Step 2: Two Cubes (Phase 1 checkpoint)

```bash
cargo run
```

**Expected**: A window opens showing two colored cubes (yellow at -0.75x, red at 0.75x). WASD moves the yellow cube. Window closes on Escape/close button.

## Step 3: Synctest Mode (Phase 2 checkpoint)

```bash
cargo run -- --synctest
```

**Expected**: Window opens showing two players on a grid, both controllable with the same keyboard. No desync warnings in console. Console shows `Frame: N, rollbacks: 0, desync: false`.

## Step 4: P2P Multiplayer (Phase 4 checkpoint)

```bash
# Terminal 1 (host):
cargo run -- --port 9000

# Terminal 2 (peer):
cargo run -- --connect 127.0.0.1:9000 --port 9001
```

**Expected**: Both windows show the same scene. Each player controls their own character. Input delay of 2 frames. Console shows GGRS events with no desyncs.

## Step 5: Full Integration (Phase 5 checkpoint)

```bash
# Create a test mod
mkdir -p mods/test-mod
echo '{"name":"test-mod","version":"1.0.0","assets":["models/hero.gltf"]}' > mods/test-mod/mod.json

# Run with mods
cargo run -- --mod-dir mods/test-mod --synctest
```

**Expected**: Game loads with modded hero model. All systems (rendering, rollback, asset loading) work together.

## Validation Commands

```bash
cargo build --workspace         # Compile all crates
cargo test --workspace          # Run all tests
cargo clippy --all-targets      # Lint check
cargo bench --workspace         # Run benchmarks
cargo doc --workspace --no-deps # Generate docs
```
