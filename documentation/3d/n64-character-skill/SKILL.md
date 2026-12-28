---
name: n64-character
description: Create a low-poly N64-style humanoid game character (Sculta model, vertex colors, pixel-art face texture, shared base skeleton, keyframed animations) and export it as an animated .glb for the engine.
---

# N64-style character pipeline

You build game characters that look like Nintendo 64 characters: chunky low-poly
shapes, flat vertex colors with soft baked shading, one tiny blurry face texture,
segmented limbs, and simple keyframed animation. Every character shares one
humanoid skeleton, so every animation clip works on every character.

Pipeline (all CPU, no GPU or ML models needed):

```
brief -> Sculta script -> parts .glb -> face texture -> assemble.py (skin + UVs)
      -> animate.py (clips) -> validate + contact sheet -> final .glb
```

Everything lives in this skill folder:

| Path | What it is |
|---|---|
| `skeleton.json` | The base skeleton: 16 bone names and parents. Never rename or reparent. |
| `scripts/assemble.py` | Sculta parts .glb + textures -> one rigidly skinned .glb |
| `scripts/make_texture.py` | Text pixel grid (JSON) -> small RGBA PNG |
| `scripts/animate.py` | Pose-keyframe JSON clips -> glTF animations |
| `scripts/contact_sheet.py` | CPU renderer: views x frames grid PNG for checking poses, or a GIF of a clip in motion |
| `scripts/validate.js` | Khronos glTF validator |
| `scripts/check_states.py` | Validates a `<name>.states.json` state machine against its .glb |
| `engine/` | Engine side: `ENGINE_INTEGRATION.md` (asset contract, events, states format), Rust runtime crate `n64_anim/`, Vulkan shaders |
| `animations/` | Shared clips (`idle.json`, `walk.json`, `walk_fast.json`, `run.json`, `dash.json`, `skid.json`, `teeter.json`, `jump.json`, `chop.json`, `cast.json` (the fisherman's own forward attack), `jab.json`, `up_air.json`, `down_attack.json`, `neutral_air.json`, `forward_air.json`, `cast_air.json` (forward_air for the fisherman's rod), `up_attack.json`, `cast_up.json` (up_attack for the rod), `back_air.json`, `down_air.json`, `shield.json`, `spot_dodge.json`, `roll.json`, `air_dodge.json`, `helpless.json`, `dizzy.json`, `grab.json`, `hold.json`, `pummel.json`, `throw_forward.json`, `throw_back.json`, `throw_up.json`, `throw_down.json`, `grabbed.json`, `thrown.json`, `slammed.json`, `grab_release.json`, `ledge_attack.json`, `ledge_roll.json`, `hurt.json`, `ledge_hang.json`, `ledge_climb.json`). Add new clips here. |
| `examples/` | Worked characters: `explorer.*` (basic) and `farmer/` (straw hat, plaid tiled shirt, held machete), `fisherman/` (bucket hat, striped tiled shirt, rubber boots, held rod) |

Start every new character by reading `examples/explorer.sculta`,
`examples/face.json` and `examples/farmer/` (hats, tiled cloth, held props);
copy and change them rather than writing from scratch.

## Setup (once per machine)

- Python 3.9+ with `numpy` and `Pillow`.
- Sculta: `npx -y sculta-3d ...` works with no install. For speed and offline use,
  build the native binary (`git clone https://github.com/wrong-nebula/sculta && cargo build --release`)
  and use `sculta ...` instead of `npx -y sculta-3d ...`. Commands below use `sculta`.
- Validator: `cd scripts && npm install gltf-validator`.
- Run `sculta spec` once per session and `sculta spec uv` / `sculta spec scene`
  when needed. Never guess Sculta syntax; the spec is the source of truth.
  Note: Sculta has no `x[0]` indexing. Pass whole tuples (`color=SKIN`).

## Conventions (must follow exactly)

**Sculta space:** Z is up, units are metres, the character faces **-Y**, and the
character's **left is +X**. Sculta converts to glTF on export (glTF: +Y up,
faces +Z, left is +X). The engine sees standard glTF.

**One part per bone.** Name each Sculta part after its bone in `skeleton.json`.
Extra pieces that move with a bone are named `<bone>__<piece>`
(`head__nose`, `head__hair`, `spine__belt`, `hand_l__sword`).
Parts are separate meshes that may overlap. Do not union them.

**The pivot is the joint.** End every part with `| pivot((x, y, z))` set to
where that bone rotates. Every `<bone>__piece` uses the same pivot as its bone.
assemble.py reads joint positions from the pivots of the parts named exactly
like a bone. `root` is always at the origin on the ground.

Joint positions in the example (chibi, about 1 m tall). Scale them for other
body types, but keep the same layout:

| Bone | Parent | Joint (x, y, z) in Sculta | Part shape in the example |
|---|---|---|---|
| root | - | (0, 0, 0) | (no part) |
| hips | root | (0, 0, 0.40) | box |
| spine | hips | (0, 0, 0.44) | box, bevelled vertical edges |
| head | spine | (0, 0, 0.66) neck | sphere r 0.17, centre z 0.84 |
| upperarm_l / _r | spine | (+/-0.165, 0, 0.64) shoulder | box, hanging down |
| forearm_l / _r | upperarm | (+/-0.165, 0, 0.515) elbow | box |
| hand_l / _r | forearm | (+/-0.165, 0, 0.41) wrist | icosphere subdiv 0 (mitt) |
| thigh_l / _r | hips | (+/-0.07, 0, 0.38) hip | box |
| shin_l / _r | thigh | (+/-0.07, 0, 0.22) knee | box |
| foot_l / _r | shin | (+/-0.07, 0, 0.06) ankle | bevelled box, toes toward -Y |

Rest pose: standing straight, arms hanging down at the sides (not a T-pose),
feet flat on z = 0. All clips assume this pose.

## N64 style rules

- **Triangles:** 300-800 for the whole character (assemble.py warns above 800).
  Use low `segs`/`rings`/`subdiv`: head `sphere(segs=10, rings=8)`, hands and
  nose `icosphere(subdiv=0)`, limbs plain boxes.
- **Proportions:** big head (25-35% of height), chunky mitt hands with no
  fingers, wedge or box feet, simple blocky limbs. Readability beats detail.
- **Color:** 5-8 flat colors per character, chosen to read from far away.
  Color every part with `vcolor(color=C, sun=SUN, ambient=0.5)` using the shared
  `SUN = (0.3, -0.6, 1.0)` so all characters get the same baked light.
  Use `| flat()` on boxes and `| smooth(60-80)` on rounded parts.
- **Textures:** only where color can't do the job: one face texture per
  character, at most 2-3 small decals (emblem, belt buckle), and at most one or
  two tiled cloth patterns (plaid, denim, straw weave). 32x32 (max 64x64),
  power of two, 16 colors or fewer, 1-pixel transparent border.
- **Depth tricks:** separate small meshes for nose, ears and hair, instead of
  painting them.
- Design **original** characters. Don't copy existing game characters' looks,
  logos or emblems.

## Step 1: Brief

Before modelling, write a short brief in the character's folder (`brief.md`):
role, silhouette idea, palette (name -> RGB, 5-8 entries), which parts carry
which color, what is on the face texture, height. Keep it to about 10 lines.

## Step 2: Model in Sculta

Create `characters/<name>/<name>.sculta`, starting from `examples/explorer.sculta`.

1. Define palette tuples and `SUN` at the top.
2. One line per part: primitive -> optional `bevel`/`cut` -> `flat()`/`smooth()`
   -> `vcolor(...)` -> `pivot(...)`. Put `decal_anchor` on the part that gets the
   face texture (see step 3).
3. Hair, hats and helmets: a sphere or box with `cut(box(...), at=...)` to open
   the face area. Use the head's pivot (`head__hair`).
4. Export and render:

```bash
sculta eval --scene --out <name>_parts.glb --render <name>_parts.png <name>.sculta
```

   `--scene` is required, otherwise only the last part is exported. The command
   must print `OK` and every part must show `WT=ok NM=0`. The PNG shows the front
   (F), right (R), top (T) and iso views. Look at it: check proportions, color
   balance, and that feet sit on the ground with nothing floating or missing.
   Fix and re-run until it reads well.

## Step 3: Face texture (and other decals)

The face is a planar projection. In Sculta, add to the head part:

```
| decal_anchor("face", size=(W, H, 0.1), at=(0, -R, Zc), normal=(0, -1, 0), up=(0, 0, 1))
```

`R` is the head radius (the frame touches the front of the head), `Zc` is the
vertical centre of the face, and `W x H` is the area the texture covers
(example: 0.24 x 0.20 on a 0.17-radius head). Triangles that face away from the
frame get no texture, so the back of the head stays plain vertex color.

Write the pixels as a JSON grid (copy `examples/face.json`):

- Row 0 is the top of the frame. The image is seen as if looking at the
  character, so the character's left eye is on the **right** side of the grid.
- `.` = transparent: the vertex color shows through. Keep a 1-pixel transparent border.
- Map row/column to model space: `z = Zc + H/2 - (row + 0.5) * H / rows`,
  `x = -W/2 + (col + 0.5) * W / cols`. Use this to keep eyes and mouth clear of
  the nose mesh. In the example the nose covers rows 15-22, so the mouth sits at rows 25-27.
- N64 faces are bold: big eyes (5x7 pixels or more on a 32-pixel grid), a pupil
  of 2-3 dark pixels, a 1-2 pixel brow, and a simple mouth. No antialiasing or
  gradients; the bilinear filter softens them for you.

```bash
python3 scripts/make_texture.py face.json --out face.png --preview face_preview.png
```

Other decals work the same way: add another `decal_anchor("emblem", ...)` on
another part and pass another `--decal`. Limit: one textured decal per part.

### Tiled cloth textures (plaid, denim, stripes)

For a pattern that covers a whole part, use a small repeating tile instead of a
decal:

1. In Sculta, color those parts white so only the baked shading remains:
   `vcolor(color=(1, 1, 1), sun=SUN, ambient=0.5)`.
2. Write the tile as a JSON grid with no `.` pixels. It must repeat seamlessly
   (the left edge continues from the right edge, the top from the bottom).
   Build it with `make_texture.py plaid.json --tile --out plaid.png --preview plaid_preview.png`;
   the preview shows 3x3 repeats so you can check the seams.
3. Pass `--tile <part>=plaid.png:<metres per repeat>` to assemble.py once per
   part (0.10-0.15 m reads well at this scale). The texture is box-mapped and
   **multiplied** by the vertex color.

Solid-colored trim (collars, cuffs, pockets) stays as separate vertex-colored
`<bone>__piece` parts. A part can have a decal or a tile, not both.

### Hats and held props

- Hats are `head__*` pieces with the head's pivot: a flat `cyl` brim, a `cone` or
  `cyl` crown, and a slightly larger `cyl` band. In Sculta, `cyl`/`cone` `at=` is
  the **centre**, not the base.
- Hair under a hat is a `head__hair` sphere cut open at the face.
- A held item is a `hand_r__*` (or `hand_l__*`) piece with the hand's pivot, so
  it follows every animation. Flat blades and tools: write the side profile as
  `extrude2d([(down, back), ...], -t, t) | rot(0, 90, 0) | move(hand position)`.
  After `rot(0, 90, 0)`, the profile's first coordinate points down (negative =
  up) and its second points along **+Y, backward**: use **negative** second
  values to point the item forward. Rotate the profile points beforehand to tilt
  the item. See `examples/farmer/farmer.sculta` (machete tilted 30 degrees down)
  and `examples/fisherman/fisherman.sculta` (rod pointing forward and up).
  Check the direction in the side view of the parts render (toes point forward).
- Check held items in the walk/run contact sheets: they must not pass through the legs.

## Step 4: Assemble

```bash
python3 scripts/assemble.py --in <name>_parts.glb --skeleton skeleton.json \
    --decal face=face.png [--tile spine=plaid.png:0.12 ...] --out <name>_rigged.glb
```

This merges all parts into one mesh with rigid skinning (every vertex is 100%
on its part's bone), builds the bone hierarchy from the pivots, adds planar UVs
for decals, and embeds the textures. It prints a JSON report. Fix every warning
(triangle budget, texture size or border). It stops with an error if a part
name doesn't map to a bone or a bone has no part.

## Step 5: Animations

Clips live in `animations/*.json` and are shared by all characters. Reuse
existing clips first. Write a new clip only when needed, and keep it generic,
because it will run on every character.

```bash
python3 scripts/animate.py --in <name>_rigged.glb \
    --anim animations/idle.json --anim animations/walk.json --out <name>.glb
```

Clip format: see the docstring at the top of `scripts/animate.py` and the two
examples. The essentials:

- `keys` hold key poses: `"rot": {bone: [x, y, z] degrees}`,
  `"move": {bone: [x, y, z] metres}` (offset from rest).
- Each key's `"ease"` shapes the segment that starts at it: `inout` (default),
  `in`, `out`, `linear`, `hold`. With `"smooth": true` only `hold` and `linear` matter.
- `"smooth": true` (use it for every new clip): motion flows *through* the key
  poses instead of stopping at each one. Stop-and-go is what makes a clip look stiff.
- `"lag": {"head": 0.03, "forearm": 0.03}`: seconds a bone trails behind the
  body, so everything doesn't arrive at once. 0.015-0.05 for fast moves, up to 0.14 for idle.
- `"ground": "feet"` keeps the lowest sole exactly on the floor (idle, walks,
  standing attacks); `"clamp"` only stops it sinking below (runs, jumps). It is
  measured on each character's own shoes, so `hips` only needs the bob.
- `{"t": 0.5, "mirror": 0}` copies key 0 with left and right swapped. Author
  half a walk or run cycle and mirror it.
- `"loop": true` closes the loop exactly. Put travel on `root`, keyed at `t=0`
  and `t=duration`. You then get both `walk` (root motion) and `walk_inplace`.
  Put vertical bob on `hips`, never on `root`.

Rotation axes are the same for every bone (bones have no rest rotation):

| Axis | Positive rotation does |
|---|---|
| X | hanging limbs swing **backward** (-X = forward); spine/head bend **forward**; shin + = knee bends naturally; forearm - = elbow bends naturally; foot + = toes down |
| Y | turn toward the character's **left** |
| Z | from hanging: left arm raises **outward** (right arm uses -Z); spine leans to the character's **right**. Once an arm is raised above horizontal by X, the sign flips: use **-Z** to spread the raised left arm outward (+Z for the right). |

Two rules the tools enforce or check for you:

- Keep each bone's change between consecutive keys **under 150 degrees**.
  Bigger swings take the short way round (an arm thrown forward-up swings back
  over the shoulder instead). animate.py warns; add an in-between key or reduce
  the swing.
- Z is applied after X, in the parent's frame, which is why its direction
  flips for raised limbs. Check raised-arm poses in the front view.

Animation craft for this style:

- Think in key poses first (contact, passing, extreme, anticipation, follow-through),
  then timing. 2-5 keys per second is plenty. N64 motion is snappy, not floaty.
- Exaggerate: 30-60 degree limb swings, clear silhouettes, a hip bob of 2-5 cm. Twist the hips and
  `spine` against each other, and turn the `head` back so the face still looks ahead. When the body
  twists into a hit, turn the striking `upperarm` back with Y so the hit still points forward.
- Respect joint limits: knees and elbows bend one way only (shin +X, forearm -X), 0-120 degrees.
- Feet must not slide or sink while planted. Check the side view across frames.
- Typical clip set: idle (2 s loop), walk (1 s loop), walk_fast (0.5 s loop, 1.28 m: the walk at full speed), run (0.4 s loop, see `animations/run.json`),
  dash (0.2 s one-shot ending on the run's first contact pose), skid (0.3 s, brake/turn),
  teeter (0.8 s loop at platform edges),
  jump (start, loop, land), attack (0.5 s), hit (0.3 s), death (1 s, no loop).
- One-shot clips (`"loop": false`) start and end on the ready stance (the first
  key of `animations/idle.json`; airborne moves use the falling pose) and list
  every bone they move in the first and last keys, so they blend into idle.
- Very fast attacks (startup under about 5 frames, like `animations/jab.json`) start already
  coiled instead, so the button press shows on its first frame.
- Root travel must match the planted foot: measure how far the sole moves back
  while it is on the floor over one cycle, and use that. Otherwise the feet slide.
  `animations/chop.json` (right-hand tool chop: anticipation, hit, follow-through,
  recover) is the reference for attacks, and `animations/jump.json` (crouch,
  takeoff, apex, contact, absorb) is the reference for airborne moves. Vertical
  motion goes on `hips`; while a foot is planted keep thigh + shin + foot = 0
  (X angles) so it stays flat, and set `"ground"` so the hips follow the bent legs. Put a `comment` on each key saying what
  the pose is.

**Frame events.** Every clip that gameplay reacts to gets an `events` list
(`{"t": 0.16667, "name": "hit", "data": {...}}`), written at the exact key time of
the moment: `footstep_l`/`footstep_r` at foot contacts, `swing` and `hit` for
attacks (put the striking bone and reach in `data`), `takeoff`/`apex`/`land`
for jumps, and `cancel_window` where the move may be interrupted. The engine
fires them; the standard names and their meaning are in
`engine/ENGINE_INTEGRATION.md` section 4. Use those names; invent new ones only
for new gameplay (`snake_case`, or `sound:<id>` / `spawn:<id>`).

From a prompt to a clip: identify the action, which hand or prop is involved,
duration and whether it loops. Then list the key poses (name and time) in the
clip's `comment` before writing angles, write the keys, compile, render the key
times, and fix what looks wrong.

## Step 5b: State machine

Each character has `<name>.states.json` next to its .glb, describing which clip
plays when (parameters, states, transitions, blend times, cancel windows).
Format and runtime rules: `engine/ENGINE_INTEGRATION.md` section 5. Start from
`examples/farmer/farmer.states.json`. When you add a clip that gameplay can
trigger, add its state, a trigger or float parameter, its entry transitions
(higher-priority moves first), and an `"when": "end"` exit for one-shot clips.

```bash
python3 scripts/check_states.py <name>.states.json    # must print "ok": true
```

## Step 6: Verify (always, before handing anything over)

```bash
node scripts/validate.js <name>.glb                       # must be 0 errors
python3 scripts/contact_sheet.py <name>.glb --out rest.png --views front,side,back,iso
python3 scripts/contact_sheet.py <name>.glb --anim walk_inplace --frames 8 --out /tmp/walk.png
python3 scripts/contact_sheet.py <name>.glb --anim chop --times 0,0.1,0.167,0.233,0.533 --out /tmp/chop_keys.png
python3 scripts/contact_sheet.py <name>.glb --anim walk_inplace --views side,iso --out walk.gif   # one per clip
```

Use the PNG sheets to check poses, and keep a GIF of each clip in the character's
folder as its preview (real speed; add `--speed 0.25` for slow motion).

Evenly spaced frames can miss the important instant of a fast move (the hit of an
attack). Always also render your **key times** with `--times`.

**Look at every sheet** (open the PNG) and check:

- [ ] Face texture sits correctly: eyes level, not hidden by the nose or hair,
      nothing on the back of the head.
- [ ] Colors match the brief; no part left white or default-colored.
- [ ] No gaps or cracks at the joints in any frame (overlap the parts more if needed).
- [ ] Each clip reads clearly from front and side; limbs don't pass through
      the body; feet are planted; first and last frames match for loops.
- [ ] assemble.py and animate.py reported no warnings; triangle count is within budget.
- [ ] Every gameplay clip has its events at the right key times; check_states.py passes.

If something is off, fix the source (`.sculta`, face JSON or clip JSON) and
re-run the chain. Never hand-edit a .glb.

## Engine contract

The full contract (including events, root motion, the state machine format and
a tested Rust runtime + Vulkan shaders) is `engine/ENGINE_INTEGRATION.md`.
Summary:

The final `<name>.glb` contains:

- One mesh node `body` with skin `base_humanoid` (16 joints, the same order for
  every character) and up to 4 joint influences per vertex (here always 1, weight 1.0).
- `COLOR_0` (float RGBA, **linear**, as the glTF spec requires) on every vertex.
  Render to an sRGB target, or convert.
- Material `vertex_color` (no texture).
- `decal_<name>` materials: `baseColorTexture`, sampler LINEAR/LINEAR (no mipmaps),
  CLAMP_TO_EDGE, `extras.n64.blend = "decal_over_vertex_color"`. Transparent
  texels are stored as white, so plain glTF viewers still look right.
- `tile_<n>` materials: `baseColorTexture`, sampler LINEAR/LINEAR, REPEAT,
  `extras.n64.blend = "multiply"` (standard glTF behaviour: texture x COLOR_0).
- Animations: LINEAR samplers baked at the clip's `fps` (60 for the shared clips). `extras.loop` and
  `extras.root_motion` are set on each clip.

Fragment shading the engine should use (this matches contact_sheet.py):

```glsl
vec4 t   = texture(tex, uv);                 // decal_* and tile_* materials only
vec3 c   = (blend == DECAL) ? mix(vColor.rgb, t.rgb, t.a)   // decal over vertex color
         : (blend == MULTIPLY) ? vColor.rgb * t.rgb         // tiled cloth
         : vColor.rgb;                                       // plain vertex color
float l  = 0.55 + 0.45 * max(dot(n, L), 0.0); // keep it soft: shading is already baked
outColor = vec4(c * l, 1.0);
```

Compute lighting per vertex (Gouraud) for the authentic look. Optional extras:
3-point N64 filtering, 16-bit color with dithering, 320x240 render target.

## Troubleshooting

| Symptom | Fix |
|---|---|
| `expected ')', got '['` from Sculta | No indexing. Pass tuples whole. |
| Only one part in the .glb | Add `--scene` to `sculta eval`. |
| `part 'x' does not map to a bone` | Rename the part to a bone name or `<bone>__piece`. |
| Face is mirrored or upside down | The grid is the front view: character's left = grid right, row 0 = top. |
| Face too small or too high | Change `size` and `at` of `decal_anchor`, then re-export. |
| A limb rotates around the wrong point | That part's `pivot` is wrong. It must be the joint, not the part centre. |
| Clip looks fine on one character and broken on another | Joint positions differ too much. Keep proportions close to the table above, or scale the move offsets. |
| Colors look dark in a custom viewer | COLOR_0 is linear. Convert to sRGB on output. |
| Hat floats or sinks into the head | `cyl`/`cone` are centred on `at`. Put the centre at base + height/2. |
| Plaid shows seams | The tile isn't seamless. Check the 3x3 preview; edges must continue across. |
