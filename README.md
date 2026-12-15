# Game Engine

A Rust + Vulkan engine for a competitive **platform fighter** with
**rollback netcode**, data-driven mods and an old-school **N64 / PS1** look.

Status: engine foundations work (rendering, skinned animation, ECS with
rollback snapshots, GGRS peer-to-peer). The fighting gameplay itself is
specified but not built yet. See [Project status](#project-status).

![The farmer character in the engine](documentation/3d/farmer/farmer_views.png)

## Quick start

```bash
git clone https://github.com/luissantana1/game-engine.git
cd game-engine
cargo run -p engine-core
```

A window titled **Game Engine** opens with the farmer character cycling
through its animations (idle, walk, chop, jump). Run it from the repository
root: assets are loaded from `assets/` by relative path.

The first build compiles all dependencies and takes a few minutes.

## Requirements

| | |
|---|---|
| Rust | Stable, edition 2024 (`rust-toolchain.toml` selects it; install with [rustup](https://rustup.rs)) |
| GPU | Any GPU with a Vulkan 1.0+ driver |
| C/C++ compiler | Needed to build Dear ImGui (`imgui-sys`) |

Shaders are compiled from GLSL/WGSL to SPIR-V at build time by `naga`, so no
Vulkan SDK or `glslc` is needed.

**Linux.** Install the Vulkan loader and your GPU's Vulkan driver, plus a
C/C++ toolchain. For example:

```bash
# Debian / Ubuntu
sudo apt install build-essential libvulkan1 mesa-vulkan-drivers libxkbcommon-dev
```

```bash
# Arch / CachyOS
sudo pacman -S base-devel vulkan-icd-loader vulkan-radeon   # or vulkan-intel / nvidia-utils
```

Wayland and X11 both work. On Wayland the window appears once the first
frame is drawn.

**Windows.** Up-to-date GPU drivers include Vulkan. Install the Visual Studio
Build Tools ("Desktop development with C++") for the MSVC compiler.
`docs/intel-workarounds.md` covers issues seen on Intel integrated GPUs.

**macOS.** Vulkan runs through MoltenVK: install the
[LunarG Vulkan SDK](https://vulkan.lunarg.com/sdk/home). CI builds and tests
on macOS, but rendering there is less tested.

## Running

```bash
cargo run -p engine-core -- [OPTIONS]
```

| Option | What it does |
|---|---|
| *(none)* | Local session with the demo scene |
| `--synctest` | Local sync test: every frame is re-simulated from a snapshot and checksums are compared (finds non-determinism) |
| `--input-delay <N>` | Input delay in frames (default 2) |
| `--matchbox <URL>` | Peer-to-peer rollback session through GGRS + Matchbox, e.g. `ws://127.0.0.1:3536/room` |
| `--connect <ADDR>` | Connect to the UDP relay server (`crates/server`). Incomplete: remote inputs are not applied yet |
| `--mod-dir <PATH>` | Load mods from a directory |
| `--full-screen` | Borderless full screen (F11 toggles it while running) |
| `--auto-exit-after-seconds <N>` | Quit after N seconds (benchmarks, CI smoke runs) |

**Controls.** ↑ / ↓ zoom the camera, ← / → orbit it, F11 toggles full screen.
W A S D and Space are read as rollback inputs, but nothing in the current
demo scene uses them yet.

**Peer-to-peer test.** Start a Matchbox signaling server (for example
`cargo install matchbox_server && matchbox_server`, which listens on port
3536), then run two engines with the same room URL:

```bash
cargo run -p engine-core -- --matchbox ws://127.0.0.1:3536/room
```

**Relay server.** `cargo run -p server -- 8765` starts the UDP server;
`scripts/test-networking.sh` starts a server and two clients.

The renderer currently prints a `DEBUG: render_frame ...` line several times
per frame to the terminal. That is expected output, not an error.

## Checks (same as CI)

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

`.cargo/config.toml` builds with `-D warnings`, so any warning fails the
build. CI (`.github/workflows/ci.yml`) runs these on Linux, Windows and
macOS. A few tests that need a real GPU are `#[ignore]`d; run them with
`cargo test -- --ignored`.

## Repository layout

| Path | Contents |
|---|---|
| `crates/engine-core` | The game binary: window, main loop, game systems, character loading (`characters.rs`), CLI |
| `crates/rend3` | Vulkan renderer (vulkanalia): PBR and N64 material shading, GPU skinning, shadows, Forward+ light culling, glTF loader, ImGui overlay. Shaders in `shaders/` |
| `crates/ecs-core` | Archetype ECS with snapshot/restore and deterministic checksums (`StableHash`). No `unsafe` |
| `crates/rollback-net` | Rollback: GGRS + Matchbox P2P session, local/sync-test session, input encoding, component registry, UDP transport |
| `crates/animation` | Keyframe and skeletal animation (clips, blending, bone matrices) |
| `crates/mod-loader` | Mod manifests, dependencies, enable/disable, asset overlay |
| `crates/asset-pipe` | Asset server and path resolution |
| `crates/server` | UDP relay server for `--connect` |
| `assets/characters` | Game-ready character models (`farmer`, `guy`) |
| `documentation/` | Game Design Document and design docs (`.docx`), and `3d/`: the N64 character pipeline |
| `specs/` | Specs, plans and task lists. Start with `specs/000-master-roadmap/tasks.md` |
| `3d-models/` | Local, git-ignored folder for third-party models (not in the repository) |

## Characters and animation

Characters come from the **n64-character pipeline** in
`documentation/3d/n64-character-skill/`: low-poly (300–800 triangles)
humanoids on a shared 16-bone skeleton, coloured with vertex colours plus
small pixel-art textures, with keyframed clips. Its `README.md` and `SKILL.md`
explain how to make new characters and animations (Python 3 with `numpy` and
`Pillow`; the modelling step uses the Sculta CLI via Node.js).
`engine/ENGINE_INTEGRATION.md` describes the `.glb` contract the engine
loads.

To show another character, add an entry to `DEMO_CHARACTERS` in
`crates/engine-core/src/characters.rs`. Each glTF animation becomes a named
clip; clips with root motion (such as `walk`) are skipped by the demo in
favour of their in-place versions.

## Project status

Read `specs/000-master-roadmap/tasks.md` for the full task list and the
latest reconciliation log.

- **Done:** renderer, glTF + skinned animation with named clips, N64
  materials, ECS with rollback snapshots, GGRS P2P sessions, sync testing,
  mod loading basics, relay server scaffold.
- **Next:** spec 007, core fighter gameplay
  (`specs/007-fighter-gameplay/`): deterministic movement, gravity and
  jumping, frame data, hitboxes, knockback with DI, ledges and stocks.
  Phase A starts with the simulation's number type (fixed point is the
  recommended choice, still to be confirmed).
- **Open:** `--connect` ignores remote inputs (task T-413); a two-peer GGRS
  integration test; the remaining mod-system items (spec 006); CI wasm
  build, benchmarks and release packaging (Phase 5).

The design goals are in `documentation/Game Design Document.docx`:
deterministic simulation, data-driven mods (no mod code), low system
requirements, and rendering kept separate from simulation.

## Notes for contributors and AI agents

- `AGENTS.md` holds the project's working rules for coding agents.
- Gameplay code must stay deterministic: no randomness, no wall-clock time,
  fixed 60 Hz steps, and stable iteration order. Run `--synctest` after
  changing simulation code.
- Render-only data (bone matrices, GPU handles) should not go into
  rollback state (GDD §6).
