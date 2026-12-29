# Game Engine

A Rust + Vulkan engine for a competitive **platform fighter** with
**rollback netcode**, data-driven mods and an old-school **N64 / PS1** look.

Status: engine foundations work (rendering, skinned animation, ECS with
rollback snapshots, GGRS peer-to-peer). The fighting gameplay itself is
specified but not built yet. See [Project status](#project-status).

![The farmer and the fisherman in the engine](documentation/engine-screenshot.png)

## Quick start

```bash
git clone https://github.com/luissantana1/game-engine.git
cd game-engine
cargo run -p engine-core
```

A window titled **Game Engine** opens with two characters, the farmer and
the fisherman, cycling through their animations (idle, walk, chop, jump). Run
it from the repository root: assets are loaded from `assets/` by relative path.

The first build compiles all dependencies and takes a few minutes.

## Requirements

| | |
|---|---|
| Rust | Stable, edition 2024 (`rust-toolchain.toml` selects it; install with [rustup](https://rustup.rs)) |
| GPU | Any GPU with a Vulkan 1.0+ driver |
| C/C++ compiler | Needed to build Dear ImGui (`imgui-sys`) |
| SDL3 | Gamepads and audio. Use your system's SDL3 package, or build it from source (see below) |

Shaders are compiled from GLSL/WGSL to SPIR-V at build time by `naga`, so no
Vulkan SDK or `glslc` is needed.

**Linux.** Install the Vulkan loader and your GPU's Vulkan driver, plus a
C/C++ toolchain. For example:

```bash
# Debian / Ubuntu (libsdl3-dev needs Ubuntu 25.04+ / Debian 13+)
sudo apt install build-essential libvulkan1 mesa-vulkan-drivers libxkbcommon-dev libsdl3-dev
```

```bash
# Arch / CachyOS
sudo pacman -S base-devel vulkan-icd-loader vulkan-radeon sdl3   # or vulkan-intel / nvidia-utils
```

Wayland and X11 both work. On Wayland the window appears once the first
frame is drawn.

**SDL3.** The engine uses SDL3 only for gamepads and audio; the window stays
on winit. Where there is no SDL3 package (Ubuntu 24.04, Windows, macOS),
build SDL3 from source and link it statically. This needs
[CMake](https://cmake.org) and adds a few minutes to the first build:

```bash
cargo run -p engine-core --features engine-core/sdl-from-source
```

To build without SDL at all (no gamepads or sound):
`cargo run -p engine-core --no-default-features --features animation`.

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
| `--matchbox <URL>` | Peer-to-peer rollback session through GGRS + Matchbox, e.g. `ws://127.0.0.1:3536/room`. Incomplete: it never adds the players, so the session doesn't start |
| `--connect <ADDR>` | Connect to the UDP relay server (`crates/server`). Incomplete: remote inputs are not applied yet |
| `--mod-dir <PATH>` | Load mods from a directory |
| `--full-screen` | Borderless full screen (F11 toggles it while running) |
| `--fighter` | Two-player fighter mode: the farmer and the fisherman on a stage with platforms (spec 007). Add `--synctest` to re-simulate every frame and report desyncs |
| `--stage <NAME>` | With `--fighter`: the stage to play on, a file in `assets/stages` without `.json` (default: `default`) |
| `--debug-ecb` | With `--fighter`: draw each fighter's stage-collision diamond (ECB) in orange |
| `--debug-hitboxes` | With `--fighter`: draw where fighters can be hit (blue) and active hitboxes (red) |
| `--auto-exit-after-seconds <N>` | Quit after N seconds (benchmarks, CI smoke runs) |

**Shortcut (Linux / macOS):** `./play.sh` builds the latest code and starts `--fighter`
without the per-frame debug lines. Extra options are passed on, for example
`./play.sh --debug-ecb`; `LOG=all ./play.sh` shows the full log.

**Controls.** ↑ / ↓ zoom the camera, ← / → orbit it, F11 toggles full screen (the window can also be
maximized or resized, except on Intel graphics), F3 the debug window.

| Game input | Player 1 keys | Player 2 keys (`--fighter`) | Gamepad |
|---|---|---|---|
| Up / down / left / right (run) | W S A D | Arrow keys | D-pad or left stick |
| Walk (`INPUT_WALK`, hold with left/right) | Left Shift | `/` | Light stick tilt, or left shoulder |
| Jump (`INPUT_JUMP`) | K | Right Ctrl | South face button (A on Xbox, Cross on PlayStation) |
| Attack (`INPUT_ATTACK`) | J | Right Shift | West face button (X on Xbox, Square on PlayStation) |
| Shield / dodge (`INPUT_SHIELD`) | L | Enter | Right shoulder or either trigger |

In `--fighter` mode each player has three lives: leaving the arena costs one,
and the last one standing wins. Nobody can move until the countdown says "GO!". Attack or jump then starts a rematch.
Falling next to the main platform's edge catches it (hold down to fall past):
press toward the stage or up to climb, jump to jump off, away or down to let go.
Holding shield on the ground blocks hits, but the bubble shrinks as it is held
or hit; small, it leaves head and feet open, and used up it leaves you dizzy for
3 seconds. With it up, press down to dodge on the spot, a side to roll, or jump.
Shield in the air is a dodge in the held direction; after it you can't act until
you land (or catch a ledge).
Attack while shielding (or both together) grabs, which beats a shield. Holding
someone, attack hits them and a direction throws them that way; the held player
breaks free sooner by pressing buttons.
From a ledge: up or toward the stage climbs, attack gets up with a sweep, shield
rolls onto the stage, jump jumps, down or away lets go.
The first controller connected is player 1 and the
second is player 2, and the camera follows the fighters by itself (the arrows belong to player 2).
Movement follows Melee's rules (spec 007, "Melee reference"): pressing a direction
dashes, and holding it runs (a direction still held when you land walks:
press it again to dash); the other way early in a dash dash-dances;
letting go of a run skids, and reversing turns around with a skid. Holding
the walk modifier walks instead (as in Rivals of Aether): it starts as a
slow creep and builds to a brisk walk over half a second, and walking stops
and teeters at edges while dashing and running go off them. A jump crouches
for a few frames first (let go of jump during it for a short hop) and
carries ground speed, so running jumps go about half as far again as
standing ones; the double jump takes the held direction instead.
Down after the top of a jump fast-falls (on a stick it has to be a quick
flick, as in Melee; a slow push doesn't), and landings have a short lag.
Falling out of the arena respawns. The stage has three wooden pass-through platforms: jump
up through them, and press down while standing on one to drop through.
Collision with the stage uses a Melee-style diamond (the ECB, spec 007 D11);
add `--debug-ecb` to see it.
Attack jabs; with a side held (also while running) it is a forward attack
that turns to that side; with down held, a low sweep that pops the target up;
with up held, a swing over the head. In the air: a split kick that hits both
sides, up for an overhead kick, the side you face for a heavy swing in front,
the other side for a kick behind (it never turns you), down for a stomp that
drives an airborne target straight down.
Ground attacks stop you moving, and landing during an aerial cuts it into its
own landing lag. Attacks have startup, active and recovery frames, set in
the character's file (see "Changing characters and stages").
A hit adds damage (percent, in the debug window), freezes both fighters for a
moment and launches the target: further the more damage it has. Holding a
direction as the freeze ends bends the launch (DI). The target has no control
until its hitstun ends. Launched out of the arena, a fighter respawns with 0%
and can't be hit for 2 seconds (it blinks). Tuning shared by all characters is
in `CombatRules` (`crates/fighter-sim/src/combat.rs`).

### Changing characters and stages

Speeds, jumps, attacks, throws, shield and ledge values are in
`assets/characters/<name>/<name>.fighter.json`, one file per character, and
stages are in `assets/stages/<name>.json`. Edit, save and restart the game:
nothing has to be rebuilt.

- Distances are in metres, times in frames (60 per second), speeds in metres
  per frame (`0.07` is 4.2 m/s), angles in degrees. Points are `[x, y]`; boxes
  have a `center` and a `half` size, for a fighter facing right.
- What each field means is written in `crates/fighter-sim/src`: `defaults.rs`
  (movement, stages), `attack.rs`, `defense.rs`, `grab.rs`, `ledge.rs`.
- A file with a mistake is not used: the log and the debug window (F3) name the
  file and each wrong field, and the built-in values are used instead.
- New stage: copy `default.json`, change it, and start with `--stage <name>`.
  The first platform is the main one, with the ledges, and must be `"solid"`.
- Mods (`--mod-dir`) can replace these files or add stages: put the file at the
  same path inside the mod's folder and list it in `assets` in `mod.json`. If
  several mods have it, the one with the highest `priority` wins.
- Online players need the same files. A fingerprint of them is part of the match
  state, so the session reports players whose files differ as out of sync.
  (`--fighter` itself is local only for now.)

Any controller SDL3 knows works (Xbox, PlayStation, Switch Pro and many
more), and can be plugged in while the engine runs. Keyboard and gamepad
feed the same rollback input. In the default demo scene they only show on the
debug overlay's `Input` line.

**Sound.** The engine has no sound effects of its own. Any `.wav` file in
`assets/sounds/` is loaded at start-up as a sound named after the file. The
game plays these names when they exist: `attack`, `hit`, `jump`, `step` (landings
and dashes), `fast_fall`, `pad_connected` and `pad_disconnected`.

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

Add `--features engine-core/sdl-from-source` if your system has no SDL3
package. `.cargo/config.toml` builds with `-D warnings`, so any warning fails the
build. CI (`.github/workflows/ci.yml`) runs these on Linux, Windows and
macOS, building SDL3 from source, and also checks the build without SDL.
The SDL tests use a virtual controller and a silent audio driver, so they need
no hardware. A few tests that need a real GPU are `#[ignore]`d; run them with
`cargo test -- --ignored`.

## Repository layout

| Path | Contents |
|---|---|
| `crates/engine-core` | The game binary: window, main loop, game systems, character loading (`characters.rs`), the `--fighter` mode (`fighter_mode.rs`), gamepads and audio through SDL3 (`platform/`), CLI |
| `crates/rend3` | Vulkan renderer (vulkanalia): PBR and N64 material shading, GPU skinning, shadows, Forward+ light culling, glTF loader, ImGui overlay. Shaders in `shaders/` |
| `crates/ecs-core` | Archetype ECS with snapshot/restore and deterministic checksums (`StableHash`). No `unsafe` |
| `crates/fighter-sim` | Fighter gameplay simulation (spec 007): fixed-point maths (`Fx`, Q16.16), whole-degree `sin`/`cos` from a table (`scripts/gen_trig_table.py`), boxes; fighter state, movement, jumps, attacks, hits and knockback, and stage collision with a Melee-style diamond ECB (floors, walls, ceilings, pass-through platforms). No floats in game state, so every machine computes the same match |
| `crates/rollback-net` | Rollback: GGRS + Matchbox P2P session, local/sync-test session, input encoding, component registry, UDP transport |
| `crates/animation` | Keyframe and skeletal animation (clips, blending, bone matrices) |
| `crates/mod-loader` | Mod manifests, dependencies, enable/disable, asset overlay |
| `crates/asset-pipe` | Asset server and path resolution |
| `crates/server` | UDP relay server for `--connect` |
| `assets/characters` | Game-ready character models (`farmer`, `fisherman`, `guy`) and fighter files (`*.fighter.json`) |
| `assets/stages` | Stage files for `--fighter` |
| `documentation/` | Game Design Document and design docs (`.docx`), and `3d/`: the N64 character generator |
| `specs/` | Specs, plans and task lists. Start with `specs/000-master-roadmap/tasks.md` |
| `3d-models/` | Local, git-ignored folder for third-party models (not in the repository) |

## Characters: the model generator

Characters are made with the **n64-character pipeline** in
[`documentation/3d/n64-character-skill/`](documentation/3d/n64-character-skill/).
It turns a short written brief into an animated, game-ready `.glb`: low-poly
(300–800 triangles), vertex-coloured, with one small pixel-art face texture
and keyframed clips. Everything runs on the CPU from text files, so an AI
agent (or a person) can make a character without a 3D editor.

The pipeline is written as a Claude Code skill: `SKILL.md` is the step-by-step
guide an agent follows, and the folder's `README.md` lists every file. To make
a character, ask an agent something like *"follow
`documentation/3d/n64-character-skill/SKILL.md` to make a sailor with a cap
and a blue coat"*.

### How it works

```
brief.md ─► <name>.sculta ─► Sculta ─► <name>_parts.glb ─► assemble.py ─► <name>_rigged.glb
                                                              ▲                │
            face.json / cloth.json ─► make_texture.py ─► PNGs ┘                ▼
                                       animations/*.json ─────────────► animate.py ─► <name>.glb
                                                                               │
                                     contact_sheet.py (previews), check_states.py, validate.js
```

1. **Brief** (`brief.md`): role, silhouette, a 5–8 colour palette, what goes
   on the face texture, height. About ten lines.
2. **Model** (`<name>.sculta`): one line per body part, written in
   [Sculta](https://github.com/wrong-nebula/sculta), a text-based modelling
   language. Each part is named after the bone that moves it (`head`,
   `forearm_l`, …); extra pieces use `<bone>__<piece>` (`head__hat`,
   `hand_r__rod`). Colours are baked into the vertices. Sculta exports the
   parts and a 4-view preview image.
3. **Textures** (`make_texture.py`): faces and cloth patterns are written as
   text grids of pixels in JSON and turned into 32×32 PNGs. A face is a
   *decal* projected onto the front of the head; a cloth pattern is a *tile*
   that repeats over a part and multiplies its colour.
4. **Assemble** (`assemble.py`): merges the parts into one mesh, builds the
   shared 16-bone skeleton from the part pivots, skins every vertex to its
   part's bone, adds UVs and embeds the textures. It reports the triangle
   count and warns about anything off-budget.
5. **Animate** (`animate.py`): applies clips from `animations/*.json`. A
   clip is a few key poses (bone rotations in degrees) plus timing, easing,
   and gameplay events such as `hit`, `footstep_l` or `land`. Every character
   shares the skeleton, so **every clip works on every character**.
6. **Verify**: `contact_sheet.py` renders preview grids (front/side views ×
   frames) to check faces, colours, joints and poses; `check_states.py`
   checks the character's animation state machine (`<name>.states.json`);
   `validate.js` runs the Khronos glTF validator.
7. **Use it in the engine**: copy `<name>.glb` (and `.states.json`) to
   `assets/characters/<name>/` and add an entry to `DEMO_CHARACTERS` in
   `crates/engine-core/src/characters.rs`. `engine/ENGINE_INTEGRATION.md`
   describes the file contract the engine loads (materials, vertex colours,
   clip extras, events).

Worked examples, each with its brief, source files and preview sheets:
`examples/explorer.*`, `examples/farmer/`, and `examples/fisherman/` (made from
a one-line brief to test the whole pipeline).

### Setup

- **Python 3.9+** with `numpy` and `Pillow` (`pip install numpy pillow`).
- **Node.js** for Sculta: `npx -y sculta-3d …` runs it without installing.
  To work offline, build it from source
  (`git clone https://github.com/wrong-nebula/sculta && cargo build --release`).
- Optional: the glTF validator (`cd scripts && npm install gltf-validator`).

### Example: the fisherman's commands

Run from `documentation/3d/n64-character-skill/`, with the character's
files in `examples/fisherman/` (`F=examples/fisherman`):

```bash
npx -y sculta-3d eval --scene --out $F/fisherman_parts.glb --render $F/fisherman_parts.png $F/fisherman.sculta
python3 scripts/make_texture.py $F/face.json --out $F/face.png
python3 scripts/make_texture.py $F/stripes.json --tile --out $F/stripes.png
python3 scripts/assemble.py --in $F/fisherman_parts.glb --skeleton skeleton.json \
    --decal face=$F/face.png --tile spine=$F/stripes.png:0.10 \
    --tile upperarm_l=$F/stripes.png:0.10 --tile upperarm_r=$F/stripes.png:0.10 \
    --out $F/fisherman_rigged.glb
python3 scripts/animate.py --in $F/fisherman_rigged.glb --anim animations/idle.json \
    --anim animations/walk.json --anim animations/cast.json --anim animations/jump.json \
    --out $F/fisherman.glb   # ... and the other clips in animations/
python3 scripts/check_states.py $F/fisherman.states.json --glb $F/fisherman.glb
python3 scripts/contact_sheet.py $F/fisherman.glb --anim walk_inplace --views side,iso --out $F/walk.gif
```

### Rules worth knowing

- **Never hand-edit a `.glb`.** Fix the `.sculta`, texture JSON or clip
  JSON and re-run the chain.
- **Don't rename or reparent bones** in `skeleton.json`: every clip depends
  on them.
- **Check held items in the side view:** a prop's profile uses *negative*
  values to point forward.
- **Designs must be original.** Don't copy existing game characters.
- `documentation/3d/farmer/` and `documentation/3d/guy/` are older working
  copies; `n64-character-skill/` is the current pipeline.

### In the engine

Each glTF animation becomes a named clip. The demo starts every character on
`idle` and cycles through its clips, skipping root-motion clips (such as
`walk`) in favour of their in-place versions (`walk_inplace`).

## Project status

Read `specs/000-master-roadmap/tasks.md` for the full task list and the
latest reconciliation log.

- **Done:** renderer, glTF + skinned animation with named clips, N64
  materials, character generator (tested end to end with the fisherman), ECS with rollback snapshots, sync testing, GGRS P2P sessions (tested with two
  simulated players; connecting over the internet is open, see `--matchbox`),
  mod loading basics, relay server scaffold.
- **In progress:** spec 007, core fighter gameplay
  (`specs/007-fighter-gameplay/`). Phases A and B are done: fixed-point
  maths, jump / attack inputs, and `--fighter` mode, where two players walk,
  jump, double jump and fall off a platform as the farmer and the fisherman.
  Phase C has the Melee-style movement and attacks with frame data
  (startup, active, recovery); its per-move ECB (T-623) is open. Phase D has
  hitboxes, damage, knockback, DI and hitstun.
  Phase E added ledges, stocks, winning a match and a HUD, and Phase F
  character and stage files. Phase H tests random matches: replayed, rolled
  back, and between two players on a bad connection. **Next:** online
  `--fighter` matches and presentation clean-up (Phase G).
- **Open:** `--connect` ignores remote inputs (task T-413); the remaining mod-system items (spec 006); CI wasm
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
