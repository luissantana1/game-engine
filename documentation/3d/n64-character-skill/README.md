# n64-character: N64-style character pipeline for Claude agents

This folder is a Claude Code skill. It teaches an agent to make low-poly
Nintendo 64 style humanoid characters and export them as animated `.glb` files
for the engine. Everything runs on the CPU; no GPU or ML models are needed.

## Install

Copy this whole folder into your engine project:

```
<your-engine-project>/.claude/skills/n64-character/
```

Claude Code then finds it as a skill. You can also just tell any agent:
"follow `.claude/skills/n64-character/SKILL.md` to make a character".

Requirements on that machine:

- Python 3.9+ with `numpy` and `Pillow` (`pip install numpy pillow`)
- Node.js (for `npx -y sculta-3d`, or build Sculta natively with Rust; see SKILL.md)
- Optional validator: `cd scripts && npm install gltf-validator`

## What's in here

| File | For | What it does |
|---|---|---|
| `SKILL.md` | the agent | Step-by-step instructions: conventions, style rules, modeling, textures, animation, checks, engine contract |
| `README.md` | you | This file |
| `skeleton.json` | both | The shared 16-bone humanoid skeleton. Don't rename bones; every clip depends on them. |
| `scripts/assemble.py` | agent | Sculta parts .glb + textures -> one rigged (skinned) .glb |
| `scripts/make_texture.py` | agent | Text pixel grid (JSON) -> small PNG texture (faces, decals, tiled cloth) |
| `scripts/animate.py` | agent | Pose-keyframe JSON clips -> glTF animations |
| `scripts/contact_sheet.py` | agent | Renders preview grids (views x frames) so the agent can check its work |
| `scripts/validate.js` | agent | Runs the Khronos glTF validator |
| `scripts/gltf_io.py` | scripts | Shared glTF read/write helpers |
| `scripts/check_states.py` | agent | Validates a character's state machine file against its .glb |
| `engine/ENGINE_INTEGRATION.md` | you | **Start here for the engine**: asset contract, rendering, events, root motion, state machine format, per-frame integration |
| `engine/n64_anim/` | you | Rust reference runtime crate (tested on the farmer): loads clips and events, plays them, runs the state machine, outputs skinning matrices |
| `engine/shaders/` | you | Vulkan GLSL skinning + N64 material shaders (compile to SPIR-V) |
| `animations/*.json` | both | Shared animation clips with frame events (idle, walk, chop, jump); add new ones here |
| `examples/explorer.*` | agent | Basic worked example (model source, face grid, finished .glb, previews) |
| `examples/farmer/` | both | Example with straw hat, tiled plaid shirt, held machete; `farmer.glb` has idle/walk/chop/jump with events and `farmer.states.json` is its state machine |
| `examples/fisherman/` | both | Example built from a one-line brief to test the pipeline end to end: bucket hat, tiled stripe shirt, boot tops, held rod. Reuses the shared clips and the farmer's state machine |

## Pipeline

```
brief -> Sculta script -> parts .glb -> textures -> assemble.py -> animate.py -> validate + contact sheet -> final .glb
```

## Engine side (your Vulkan code)

Read `engine/ENGINE_INTEGRATION.md`. In short:

- Vertex colors (`COLOR_0`) are linear. Render to an sRGB target or convert.
- Three material kinds: plain vertex color; `decal_*` (texture over vertex
  color by alpha, used for faces); `tile_*` (texture times vertex color, used for cloth).
  The material's `extras.n64.blend` says which one.
- One shared skeleton, so any clip plays on any character. Clips come baked at 30 fps,
  and walking clips come in two versions: `walk` (root motion) and `walk_inplace`.
- Each clip carries `loop`, `root_motion`, `duration` and frame `events` (hit, footsteps,
  takeoff, land, cancel windows) in its glTF `extras`.
- `<name>.states.json` next to each .glb is the animation state machine; the
  `engine/n64_anim` crate runs it (`cargo test` there plays the farmer).

## Typical requests to the agent

- "Make a sailor with a cap, a blue coat and an anchor tattoo."
- "Add a run clip (0.6 s loop) to the shared animations and apply it to all characters."
- "Make a palette swap of the farmer with a blue plaid shirt."
- "Add a wave animation with a `wave_peak` event and hook it into the farmer's state machine."
