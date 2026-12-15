# Handoff: N64-style character + animation pipeline

Read this first when continuing the work with a new agent. Then read
`README.md` (file map), `SKILL.md` (how to make characters and animations) and
`engine/ENGINE_INTEGRATION.md` (how the engine loads and plays them).

## Goal

Luis has a working Rust + Vulkan game engine that loads models and plays
animations. He wants a Claude agent to create new humanoid characters and their
animations from prompts, in a Nintendo 64 style, and play them in the engine.

## Decisions made (and why)

- **Modeling: Sculta** (pure-Rust CSG modeler with CLI/MCP, CPU only). It suits
  low-poly characters built from primitives. Characters are built one part per bone.
- **No ML models for rigging or animation.** The original plan was SkinTokens
  (rigging) and Chimera (animation), but both need a 14-16 GB NVIDIA GPU and
  Luis's desktop has an **AMD card with 8 GB of VRAM**. Kimodo and HY-Motion were
  also considered and rejected for the same reason. Cloud text-to-motion APIs
  (Uthana, Meshy) were researched but not adopted.
- **Rigging:** one shared 16-bone humanoid skeleton (`skeleton.json`) with rigid
  skinning (each part follows one bone). This is authentic to the N64 and makes
  every animation work on every character.
- **Animation: the agent writes keyframes itself** from a prompt (key poses with
  timing, as JSON clips), compiles them to glTF, renders contact sheets and checks
  them. Luis confirmed this is the concept he wants ("take the model, read a
  prompt and infer the animation").
- **Style:** humanoids only; low poly (300-800 triangles), vertex colours with
  baked shading, a 32x32 pixel-art face decal, small tiled cloth textures, chunky proportions.
- **Engine side:** frame events in clips, a JSON state machine per character, and a
  Rust reference runtime + Vulkan shaders for Luis to integrate.

## Current state (all tested)

- Pipeline scripts: `assemble.py`, `make_texture.py` (decals and tiles), `animate.py`
  (clips, mirror, events, big-rotation warning), `contact_sheet.py` (`--times` for key
  moments), `check_states.py`, `validate.js`.
- Shared clips in `animations/`: idle, walk (+ walk_inplace), chop, jump, all with events.
- Example characters: `examples/explorer.*` (basic) and `examples/farmer/` (straw hat,
  plaid shirt, machete; full clip set; `farmer.states.json`).
- `engine/n64_anim`: Rust crate. `cargo test` passes (3 tests). Its poses match the Python
  renderer within 0.08 mm; root motion and event timing verified.
- `engine/shaders`: GLSL compiled to SPIR-V with naga, **not yet run on a GPU**.

## Not done yet / next steps

1. Integrate `engine/n64_anim` and the shaders into Luis's engine (section 6 of
   ENGINE_INTEGRATION.md), then check the farmer in-engine: colours (sRGB), face decal
   blending, plaid tiling, animation timing.
2. Grow the shared clip library: run (0.6 s loop), wave, hit reaction, death,
   pick up, sit, idle variations. Each with events and a states.json entry.
3. Known minor issues: in the walk the machete passes close to the leg; the farmer's beard
   texture smears slightly onto the side of the head in profile.
4. Optional later: chrome/env-map materials (a `chrome_env.png` reflection texture was
   made earlier in Downloads), smooth skinning, a run with root motion.

## How to resume

Copy this folder to `<engine-project>/.claude/skills/n64-character/` on the machine with
the engine (Python 3 + numpy + Pillow, Node.js for `npx -y sculta-3d`), then ask the
agent things like:

- "Follow the n64-character skill and make a fisherman with a bucket hat and fishing rod."
- "Add a run animation to the shared clips and hook it into every character's state machine."
- "Help me integrate engine/n64_anim into my engine's render loop."
