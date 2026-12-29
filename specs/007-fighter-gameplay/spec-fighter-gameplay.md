# Spec: Core Fighter Gameplay

**Date**: 2026-12-13
**Plan**: [plan-fighter-gameplay.md](plan-fighter-gameplay.md)
**Tasks**: [tasks.md](tasks.md)
**Status**: In progress; Phases A to F and H implemented except T-623; G is open (see tasks.md). D1 and D7 are decided.

**Source docs** (in `documentation/`):

| Doc | Used for |
|-----|----------|
| `Game Design Document.docx` | Goals, scope, priorities (§3, §4, §6, §7, §9) |
| `gamestate_simulation.docx` | Movement, gravity, jump, ground collision |
| `frame_data_system.docx` | Startup / active / recovery, action state |
| `collision_hitbox_system.docx` | AABB hitboxes and hurtboxes |
| `hit_tracking_system.docx` | One hit per attack per target |
| `knockback_di_system.docx` | Angled knockback, DI, hitstun from knockback |
| `knockback_combo_system.docx` | Combo counter (its knockback formula is superseded by the DI doc) |
| `ledge_recovery_system.docx` | Ledge grab, ledge options, air control |

The source docs are code sketches. This spec keeps their mechanics and
fixes the parts that would break determinism or rollback; each change is
listed in [Changes from the source docs](#changes-from-the-source-docs).

## Overview

GDD development priority ② is "basic character movement + combat". The
engine has the deterministic core, rollback and rendering, but its only
gameplay is WASD sliding on a flat plane (`engine-core::movement_system`).

This spec adds a deterministic 2D platform-fighter simulation: up to 4
fighters on one stage, with gravity and jumping, moves defined by frame
data, hitbox/hurtbox collision, percent damage, angled knockback with
directional influence (DI), hitstun, ledges, and ring-outs with stocks.
Characters and moves are data files, so mods can add them (GDD §5).

The simulation runs inside the existing rollback stack: its state is ECS
components in the rollback `World`, its systems run in the
`RollbackSchedule`, and GGRS saves and restores it. Rendering only reads it.

## Goals

1. Same inputs → bit-identical state on every peer and platform.
2. All simulation state is in the rollback world, and only simulation
   state is (GDD §6: no render data, no bone transforms, no GPU handles).
3. Characters, stats and moves come from validated data files.
4. A playable 2-player local match, and the same match over `--matchbox`.

## Resolved design decisions

| # | Decision | Rationale |
|---|----------|-----------|
| D1 | **Fixed-point math in the simulation** (proposed; needs approval). `Fx`: Q16.16 in an `i32` newtype. Angles are integer degrees; `sin`/`cos` come from a precomputed literal table; no `f32` in simulation state or systems. | GDD §11 lists float determinism as a risk. The DI doc uses `cos`, `sin`, `sqrt`, whose results are not guaranteed identical across platforms and libm versions. Integers are exact. Cost: a small math module and conversions at the render boundary. |
| D2 | New crate `crates/fighter-sim`, depending only on `ecs-core` and `rollback-net` (no rend3, winit, animation). | GDD §4.3 / §13: simulation separate from rendering. The crate can be tested headless and deterministically. |
| D3 | Simulation state stays ECS components in the rollback `World`. | Reuses snapshots, checksums, `GgrsGameSession` and the sync test as they are. |
| D4 | `SkeletalMeshComponent` and `AnimatorComponent` move out of the rollback world into an engine-core presentation store. The clip and time to show are derived from the fighter's `(action, action_frame)`. | GDD §6. Today they are snapshotted and checksummed every frame. Deriving the pose from simulation state makes it rollback-correct without saving it. |
| D5 | Hit tracking is a `hit_mask: u8` on the attacker (bit *n* = player *n* already hit), cleared when an attack starts. | The doc's `HashSet<u32>` has a non-deterministic iteration order and clears every 120 frames, which lets a long move hit twice. |
| D6 | The simulation is 2D on the X/Y plane. The renderer places fighters at world `(x, y, 0)` facing ±X; the camera looks down −Z. | GDD §9: side view, not first person. |
| D7 | Character files are JSON (implemented 2026-12-27), loaded with `serde_json`, which is already a workspace dependency. Decimal values are converted to `Fx` once, at load. | GDD §5.2 allows `.ron` or `.json`; JSON matches `mod.json` and adds no dependency. |
| D8 | Hitstun = `knockback × hitstun_factor` (DI doc), replacing the frame-data doc's fixed 20 frames. | One rule for all moves; stronger hits stun longer. |
| D9 | Jump and attack trigger on the **press** edge. Last frame's buttons are part of the fighter state. | Holding a button must not repeat jumps; edge detection must be rolled back with everything else. |
| D10 | Up to 4 fighters; the `u8` hit mask allows 8 later (GDD §3.1). | |
| D11 | **Melee-style ECB** (environmental collision box, approved 2026-12-15): stage collision uses a diamond of four points (top, bottom, left, right) relative to the fighter's position, not a body box. Bottom = floors and landing, left/right = walls (and ledge range in Phase E), top = ceilings. The shape comes from **data per state and per action frame**, in `Fx`; Melee computes it from animation bones, here the bones are sampled offline into tables (Phase C), so the simulation never reads animation. Grounded, the bottom point is locked to the position. Stages have solid and pass-through platforms; dropping through freezes the ECB below the platform for `drop_lock_frames` (9, as in Melee). See "Environmental collision box". |
| D12 | **Run by default, walk with a modifier** (approved 2026-12-15), as in Rivals of Aether: left/right alone dashes, then runs (`dash_speed`, `run_speed`); `INPUT_WALK` held walks: it starts at a creep (`walk_start_speed`, 0.6 m/s) and builds to `walk_speed` (2.1 m/s, half the run; Melee's walk is usually ~0.7 of its run) over about 0.5 s, so a keyboard, which has no analog tilt, still gets slow steps from a tap and a brisk walk from holding. Gamepads set `INPUT_WALK` for a light horizontal stick tilt (stick pushed ≤ ~73% overall) or the left shoulder; keyboards use Left Shift (P1) and `/` (P2). Since T-625 to T-629 the rest follows Melee: dash dance, skids, teeter, jumpsquat, short hop, air friction, fast fall, landing lag (see "Melee reference"). | Keyboards and D-pads have no analog tilt, so walking needs a button; the stick keeps the natural light-tilt walk. | Melee's per-animation ECB is what makes moves like aerial interrupts, drop cancels and platform tech possible; mobility depends on it. Data tables instead of bones keep it deterministic and independent of the renderer (D2). |

## Scope

In scope:

- `Fx` fixed-point type, trig table, `StableHash` for it
- Input bits for jump and attack, press-edge detection
- Movement: walk, gravity, jump, double jump, air control, facing
- Stage: one main platform with two grabbable ledges and blast zones
- Action state machine with frame data (startup / active / recovery)
- Hitbox / hurtbox AABB collision, one hit per attack per target
- Damage (percent), knockback with angle, DI, hitstun, combo counter
- Ledge grab with an invulnerability window, ledge jump and climb
- Ring-out, stocks, respawn, match end
- JSON character and stage files with validation; loading from mods
- Presentation: pose from action state, side camera with dynamic zoom,
  optional hitbox debug draw
- Tests: unit tests per system, a determinism property test, sync test

Out of scope (later specs):

- Special moves, fast fall, items
- Multiple stages or moving platforms
- Audio (GDD §5.1 lists it for mods; no audio system exists)
- Replays (per-frame inputs make them possible; not built here)
- Online matchmaking, more than 4 players
- A `--connect` / dedicated-server path (master task T-413)

## Data model

All simulation fields are integers or `Fx`. Every component is `Clone`,
`StableHash` and registered for rollback.

```rust
/// Q16.16 fixed point. 1.0 == Fx(65536).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Fx(pub i32);

pub struct Vec2Fx { pub x: Fx, pub y: Fx }

/// One per fighter entity.
pub struct Fighter {
    pub player: u8,                 // 0..4, index into inputs and hit masks
    pub character: CharacterId,     // index into CharacterRegistry (not rollback state)
    pub position: Vec2Fx,
    pub velocity: Vec2Fx,
    pub facing: Facing,             // Right | Left (`Facing::sign()` = ±1)
    pub grounded: bool,
    pub jumps_left: u8,
    pub action: Action,
    pub action_frame: u16,
    pub hitstun: u16,
    pub damage: Fx,                 // percent
    pub stocks: u8,
    pub ledge: Option<LedgeId>,
    pub invulnerable: u16,          // frames left
    pub attack_id: u32,
    pub hit_mask: u8,               // D5
    pub combo_counter: u16,
    pub combo_timer: u16,
    pub prev_buttons: u32,          // D9
}

pub enum Action {
    Idle, Walk, Airborne,
    Attack { mv: MoveId },
    Hitstun,
    LedgeHang,
    Respawning,
    Defeated,
}

/// One per match.
pub struct MatchState {
    pub frame: u32,
    pub next_attack_id: u32,
    pub stage: StageId,
    pub phase: MatchPhase,          // Countdown | Playing | Finished { winner: Option<u8> }
}
```

Read-only data, loaded once and identical on every peer. It is not in the
rollback world; its content hash is checked when a session starts:

```rust
pub struct CharacterDef {
    pub name: String,
    pub walk_speed: Fx, pub air_speed: Fx, pub air_accel: Fx,
    pub jump_velocity: Fx, pub double_jump_velocity: Fx, pub max_jumps: u8,
    pub gravity: Fx, pub max_fall_speed: Fx, pub weight: Fx,
    pub hurtbox: Aabb,              // relative to position, facing right
    pub moves: Vec<MoveDef>,        // index == MoveId
    pub model: Option<String>,      // presentation only
    pub animations: AnimationMap,   // presentation only
}

pub struct MoveDef {
    pub name: String,
    pub input: MoveInput,           // Neutral | Forward | Up | Down, ground or air
    pub startup: u16, pub active: u16, pub recovery: u16,
    pub hitboxes: Vec<HitboxDef>,
}

pub struct HitboxDef {
    pub frames: (u16, u16),         // active sub-range, inside the active window
    pub aabb: Aabb,                 // relative, facing right; mirrored when facing left
    pub damage: Fx,
    pub base_knockback: Fx,
    pub knockback_scaling: Fx,
    pub angle_deg: u16,             // 0..360, 0 = forward, 90 = up
}

pub struct StageDef {
    pub platform: Aabb,
    pub ledges: [Vec2Fx; 2],
    pub blast_zone: Aabb,
    pub spawns: [Vec2Fx; 4],
}
```

## Simulation rules

Systems run in this order in the `RollbackSchedule`, once per 60 Hz frame,
iterating fighters in ascending `player` order:

1. **Input**: read this frame's buttons; compute pressed = `buttons & !prev_buttons`.
2. **Actions**: advance `action_frame`; end attacks after
   `startup + active + recovery`; tick hitstun, invulnerability, combo timer;
   start a new attack on an attack press if the fighter is `Idle`, `Walk` or
   `Airborne` (assign `attack_id = next_attack_id++`, clear `hit_mask`).
3. **Movement**: walk or air-accelerate from left/right (not during attack
   startup on the ground, hitstun or ledge hang); jump or double jump on
   jump press; apply gravity, clamp to `max_fall_speed`; integrate position.
4. **Stage collision** (ECB, D11): update the ECB from the state; land
   when the bottom point crosses a platform top while falling (grounded,
   jumps reset); stop at ceilings with the top point; push out of walls with
   the side points; fall when the bottom point leaves the platform edge.
5. **Ledges**: a falling, airborne fighter within range of a free ledge
   grabs it (snap, zero velocity, `invulnerable = ledge_invuln_frames`).
   On the ledge: jump press → jump; toward-stage or up press → climb;
   attack press → `LedgeAttack`; shield press → `LedgeRoll`; away or down
   press → drop. The three ways up are `GetUp`s in `LedgeDef`: they rise for
   16 frames, then move in, and are grounded once they stop.
   As built (T-641): caught while falling in `Jump` or `Fall` (not while
   attacking, stunned or holding down), facing the stage or holding toward
   it. The closer of two fighters gets it. Only new presses act, and ones
   made during `catch_frames` wait for its end. The invulnerability comes
   once until the fighter lands or is hit; after 300 frames it drops.
6. **Hits**: for each attacker in an active hitbox frame, for each other
   fighter in player order: skip if already in `hit_mask`, invulnerable or
   defeated; if the mirrored hitbox overlaps the target's hurtbox, apply:
   - `damage += hitbox.damage`
   - `kb = base + (damage_after_hit × scaling) × weight_factor`
   - velocity = `kb × (cos, sin)(angle)`, x mirrored by attacker facing
   - DI: add `di_strength × normalized(stick)` (diagonals use a constant 1/√2)
   - `hitstun = kb × hitstun_factor`, action `Hitstun`, leave ledge
   - set the target's bit in `hit_mask`; increment the attacker's combo
   Hits from all attackers are decided against the state at the start of
   this step, then applied, so trades resolve the same regardless of order.
7. **Blast zones**: a fighter outside the blast zone loses a stock; with
   stocks left it respawns at its spawn point with damage 0 and
   invulnerability; otherwise it is `Defeated`. When at most one fighter
   remains, the match is `Finished`.
8. **End of frame**: `prev_buttons = buttons`; `MatchState.frame += 1`.

### Attacks as built (T-621, T-622)

- `Action::Attack { mv }` on the ground, `Action::Aerial { mv }` in the air.
  The frame of the press is startup frame 0; the first active frame is
  `action_frame == startup`; the fighter can act again on frame
  `startup + active + recovery`. No input buffer.
- An attack starts from any ground state except the jumpsquat, landing lag
  and another attack (so also from a dash, run or skid, sliding by
  traction), and from a jump or fall. It wins over a jump pressed on the
  same frame.
- Move choice: held up or down, then a side (in the air, away from the
  facing is back), then neutral. If the character
  has none of those for the ground (or the air), its first move for it.
- Ground attacks take no movement input and turn to a held side at the
  start. Sliding off an edge cancels them into a fall.
- Aerials keep gravity, drift, fast fall and a running jump's momentum, but
  can't jump or turn. Landing cuts them into `MoveDef::landing_lag`.
- `attack_id` is counted per fighter (`Fighter::attack_id`) instead of
  `MatchState::next_attack_id`: with `player` it is just as unique, and
  fighters stay independent. `hit_mask` comes with hits (T-632).

### Shield and dodges as built (`defense.rs`)

First out of scope, added on request. Melee's rules with our own numbers
(`ShieldDef`, `DodgeDef`).

- `INPUT_SHIELD` (bit 8) held in any free ground state raises the shield. It
  drains while held, regrows otherwise and loses each blocked hit's damage;
  the bubble's radius follows its strength. A hitbox touching the bubble is
  blocked (hitlag for both, then shield stun and a push away from the
  attacker); one that reaches only the body outside it hits.
- At zero it breaks: `Dizzy` for 180 frames or until hit.
- From a shield: jump at once, attack = `Grab`, down = `SpotDodge`, a newly
  pressed side = `Roll`, letting go = `ShieldDrop` (8 frames).
- `AirDodge`: a burst in one of 8 directions, no gravity for 28 frames, then
  `Helpless` until landing or a ledge. Landing keeps the sideways speed (a
  wavedash) and ends the protection.

### Grabs and throws as built (`grab.rs`)

First out of scope, added on request. Tuning is in `GrabDef` and `ThrowDef`.

- `Grab` (attack with shield down, on the ground): 6 frames of startup, 3
  active, 21 of recovery. Takes the closest fighter in reach, shielded or in
  the air; not one that is invulnerable, frozen, on a ledge or already held.
- `Hold` / `Grabbed`: the two store each other in `Fighter::partner`.
  `grab::resolve` runs after hits, so a hit on the same frame wins, and a hit
  on either one ends the hold. Both grabbing each other push off.
- Attack = `Pummel` (2%), a newly pressed direction = `Throw`. The target
  follows `ThrowDef::path` as `Thrown` and is launched on the release frame,
  with hitlag and DI like any hit.
- The held fighter breaks free after 90 frames + 1 per percent, 6 fewer for
  each frame with a new press; both then stagger (`GrabRelease`).

### Hits as built (T-631 to T-634)

- Hits are resolved after every fighter has moved. A hitbox is out for
  `HitboxDef::first..=last`, counted from the move's first active frame.
- **Hitlag** (added): attacker and target freeze for
  `3 + damage / 3` frames, counting only the hit's own damage.
- Launch speed = `base + damage after the hit × scaling / weight`, capped by
  `max_launch_speed`. Several fighters hitting one target on the same frame
  all deal damage; the strongest launch wins.
- A downward launch on a target standing on the floor bounces up with
  `floor_bounce` (0.8) of its speed, as in Melee.
- **DI** is read as the hitlag ends, not at the hit, so there is time to
  react. Only the part of the stick across the launch counts, scaled by the
  launch speed (`di_strength` 0.3, up to about 17 degrees), as in Melee. The
  source doc added a fixed push in the stick's direction.
- **Hitstun** = launch speed × `hitstun_factor`, counted after the hitlag:
  gravity and `launch_drag` only. Landing in it slides on until it ends.
  Launch speed is kept afterwards and wears off by `launch_drag`.
- A launch off the ground spends the ground jump, not the air jump.
- `combo` (on the attacker) counts hits on a target still in hitstun; there
  is no `combo_timer`.
- A fighter leaving the blast zone respawns with 0% and
  `respawn_invulnerable_frames` (120), one stock down (T-642). Without
  stocks left it is `Defeated`; the last one left wins, and none left is a
  draw. Nobody has control after the end, until a press starts a rematch.

### Environmental collision box

The ECB is a diamond: `bottom` and `top` points straight above the position
(offsets in Y), and `left` / `right` points at `side_y` above the position,
`half_width` to each side. It is part of `Fighter` (rollback state) because
it changes with state and is needed from the previous frame.

| Rule | Behaviour |
|---|---|
| Shape | Grounded: `CharacterDef::ecb_ground`, with `bottom = 0` (locked to the position). Airborne: `ecb_air`; its bottom usually sits above the feet and is **never below them** (`bottom ≥ 0`, as Melee clamps it). From Phase C an action can give one ECB per frame (`MoveDef::ecb`), baked from its clip's bones; missing frames use the state's shape. |
| Landing | Falling, the bottom point was on or above a platform top last frame and is on or below it now (swept, so no fall speed passes through), and the position is inside the platform's X range → position on the top, grounded, jumps refilled, ECB = ground shape. A bottom point closer to the feet lands sooner: that is how aerials that reach down land early. A dropped-through platform is skipped (below). |
| Edges | Grounded fighters stay up while the bottom point (the position) is over the platform; past the edge they fall with the ground jump spent. (Walking will teeter instead, T-628.) |
| Walls | A solid platform pushes the diamond out sideways until it only touches: a side point on the wall, or the diamond's slope at the platform's corners (2026-12-29; before, only side points counted and fighters drifted in past a corner). Speed into the wall stops. |
| Ceilings | Rising, the top point crossing the underside of a solid platform → stopped just below it, upward speed 0. |
| Pass-through platforms | Only their top counts: fighters jump up through them and land on them. Down **pressed** while standing on one drops through: airborne, ground jump spent, downward speed `drop_speed`, horizontal speed clamped to air speed, and that platform **ignored** by landing (`Fighter::skip_platform`) until the bottom point is below it. |
| Lock | Leaving the ground (jump, walking or running off, dropping through) sets `ecb_lock = airborne_lock_frames` (10). While it is above 0 only the **bottom point** keeps its height (at the feet); the other points follow the state's shape. It counts down once per frame (Phase D: hitlag also counts it down). |
| Blast zones | Use the position, not the ECB. |

Validation (`Ecb::problem`, used by Phase F): `bottom ≥ 0`, `top > side_y > bottom`, `half_width > 0`, and every
ECB at least 0.1 m tall and wide, so a shape can't collapse to a point.

Tuning constants (`ledge_invuln_frames`, `hitstun_factor`, `di_strength`,
grab range) live in the stage/rules file, not in code.

### Melee reference: how movement and the ECB actually work

Read on 2026-12-15 from the community decompilation of Melee
([doldecomp/melee](https://github.com/doldecomp/melee): `src/melee/ft/ftcommon.c`,
`ftwalkcommon.c`, `kinds/ftCommon/ftCo_{Walk,Dash,Run,RunBrake,KneeBend,Jump,JumpAerial,Fall,Landing,Pass,Ottotto}.c`,
`src/melee/mp/mpcoll.c`). This section restates the **rules** in our own
words so we can design against them. No code or data was copied: the
per-character values and the shared thresholds live in the game's data
files, which we don't use; our values are our own and tuned to our
characters. Melee's stick is analog; where it reads "flick", that means the
stick crossed a threshold within a few frames.

**Ground**

| State | Rule |
|---|---|
| Walk | Entered when the stick is pushed (not flicked) forward past a small threshold. Target speed = stick X × max walk speed, so walking is analog. Acceleration tapers off as speed nears the target. Three walk animations (slow, middle, fast) are chosen by current speed. |
| Dash | Entered by a **flick** to the side. Sets an initial dash speed at once (towards the stick), then accelerates toward stick X × max run speed. A flick the other way early in the dash turns into a dash the other way (dash dance). The dash ends after a fixed number of frames. |
| Run | Follows a dash while the stick is held forward. Accelerates toward stick X × max run speed, tapering near it. Run animation speed = ground speed ÷ a per-character scale. |
| Run brake | Stick released while running: decelerate by traction × a multiplier for a fixed number of frames (a skid), then stand. Pressing back during it turns around, and the turn **continues from the brake's animation frame**: one skid, not two. |
| Turn | Stick to the other side while standing or walking turns around; a flick backwards turns into a dash the other way. |
| Friction | Above the target speed, the fighter slows by traction (ground friction) each frame instead of snapping down. Traction is stronger above walking speed. |
| Edges | **Walking can't leave a platform:** at the edge the fighter stops (speed zeroed) and **teeters**; only pushing further forward re-enters walk. **Dash and run fall off** the edge. |

**Jumps**

| State | Rule |
|---|---|
| Jumpsquat | Jump pressed on the ground → a few grounded frames of crouch first (3–4 for most characters). Traction keeps acting during them, so the fighter slides; this is the basis of wavedashing. |
| Short hop | If the jump button is released before the jumpsquat ends, the jump uses the smaller **hop** initial speed instead of the full jump speed. |
| Jump speed | Horizontal: ground speed × a carry-over factor + stick X × a jump boost, capped at a per-character maximum. Vertical: full jump or hop speed. |
| Double jump | Vertical: full jump speed × a per-character multiplier. Horizontal: **replaced** by stick X × a multiplier (old momentum is dropped). Uses one air jump. |

**Air**

| Rule | Behaviour |
|---|---|
| Gravity | Each frame `vy -= gravity`, never below `-terminal velocity`. |
| Fast fall | Only while already falling (`vy < 0`), with the stick down after a **flick** made at most a few frames ago and still held (Melee counts frames since the stick entered the down zone; jumps, drops and fast falls use the flick up): `vy` jumps straight to `-fast fall speed` and stays there (a sound plays). So a flick held from just before the top of a jump fast-falls on the first falling frame. Ours: `fast_fall_flick_frames` (4), `Fighter::down_flick_frames`. It lasts through the fall and aerials; landing, an air jump or any other state ends it. Ours: the flick is `INPUT_DOWN_FLICK` (a stick reaching ~73% down within ~66 ms of leaving the centre; keys and the D-pad always count); a slow push sets only `INPUT_DOWN`. |
| Drift | Accelerate by `base + stick X × multiplier` toward `stick X × max air speed`. Above that target the speed **decays by aerial friction** each frame (no snapping). No stick input also decays by aerial friction. |
| End of a jump | When the jump animation ends and the fall state starts, horizontal speed is clamped to max air speed: a running jump keeps its momentum only through the jump animation. |
| Landing | Normal landing has a fixed per-character landing lag before any action; traction keeps sliding the fighter meanwhile. Ours: a jump, attack or direction pressed during the lag is remembered (`Fighter::queued_presses`) and acts on the first free frame; a direction held from the air walks. |

**ECB**

| Rule | Behaviour |
|---|---|
| Source | Each frame the diamond is the bounding box of a fixed set of six bones (relative to the position): top and bottom on the centre line, left and right at mid-height plus a per-character offset. It is padded to a minimum height and width. |
| Bottom on the ground | Forced to the position (0). |
| Bottom in the air | **Clamped to never go below the position.** Aerial interrupts come from moves whose bones bring the bottom point *down towards* the feet (from its usual tucked height), not below them. |
| Smoothing | The ECB moves toward the bone-derived target by a blend factor each frame rather than jumping to it. |
| Leaving the ground | Jumping, walking or running off, and dropping through a platform all **freeze the bottom point** (the rest of the diamond still follows the bones) for 10 frames, so it stays at the feet level it had on the ground. A different path (being launched) freezes it for 5. |
| Drop through | A **downward flick** while standing on a pass-through platform: airborne, horizontal speed clamped to air speed, a small downward speed, that platform **ignored** until the fighter is clear of it, and the bottom point frozen as above. |

**Where our engine differed** (fixed by the tasks T-624 to T-629):

1. ~~Our airborne ECB bottom could go below the feet; the drop used a
   negative bottom.~~ Fixed in T-624: `bottom ≥ 0`, the drop skips the
   platform.
2. ~~We switched to the air shape at once on leaving the ground.~~ Fixed in
   T-624: the bottom point stays frozen for 10 frames.
3. ~~Our lock froze the whole diamond.~~ Fixed in T-624: only the bottom
   point. (Melee also eases the ECB toward its target each frame; ours
   snaps. That matters once shapes come from animations, T-623.)
4. ~~No jumpsquat, short hop, fast fall, dash, run brake, teeter or
   landing lag.~~ Added in T-625 to T-629 (`fighter_sim::Action`).
5. ~~Ground speed snapped.~~ Speeds now accelerate, and slide with traction.
6. ~~Air: momentum kept with no input and while holding a running jump;
   double jump kept momentum.~~ Air friction, the clamp to air speed when
   the jump state ends (`jump_frames`, ~a full jump's flight, standing in
   for Melee's jump animation; until then a running jump keeps its extra
   speed, decaying by air friction), and the double jump replaces horizontal speed.
7. Walking and running differ by a held modifier (D12), not by flick vs
   push. Keyboards and D-pads can't push gently, so we keep the modifier and
   treat a digital press as a flick (dash), the modifier as a push (walk).
   As in Melee, only a **fresh** press dashes: a direction held from
   before (landing, the end of a skid, a teeter) walks at full walk speed;
   press it again to dash. On a stick a slow push walks and a flick dashes.
   Reversing works through the **whole** dash (16 frames), so a dash dance
   at a human tempo never turns into a run and its skid; and left and right
   both held is **neutral**, except for its first 3 frames
   (`movement::KEY_ROLL_FRAMES`), where the key pressed last wins
   (`Fighter::last_dir`, `both_frames`), so rolling from one key to the
   other turns cleanly instead of braking.
8. Differences that remain: walking and standing turn instantly (Melee has
   a short turn state), there is no crouch yet, so the drop through a
   platform is a plain down press (Melee drops from a crouch or a flick),
   and the ECB snaps to its new shape instead of easing (T-623).

**Our movement states** (`fighter_sim::Action`) and their clips: Idle
(`idle`), Walk (`walk_inplace` while speeding up, `walk_fast_inplace` at
full walking speed, switched in step as Melee switches its walks), Dash (`dash`), Run (`run_inplace`), RunBrake
and RunTurn (`skid`), JumpSquat (the start of `jump`), Jump and Fall
(`jump`, by vertical speed), Landing (the end of `jump`), Teeter
(`teeter`). The view picks the clip from the action; nothing in the
simulation depends on animation.

## Validation (GDD §5.3)

A character or stage file is rejected, with a message naming the field, if:

- a required field is missing or has the wrong type;
- a number is outside its range (e.g. `gravity` in (0, 10], `startup ≥ 1`,
  `angle_deg < 360`, `max_jumps ≤ 4`, AABB sizes > 0);
- a hitbox frame range falls outside its move's active window;
- move inputs collide (two moves bound to the same input and ground/air);
- the referenced model or texture is missing (presentation warning only).

Rejected mods are skipped; the match never starts with a partly loaded
character. Every peer must load the same characters: the session compares
a `StableHash` of the loaded definitions and refuses to start on mismatch.

## Presentation

- Fighter position `(x, y)` → world `(x, y, 0)`; `facing` rotates the model
  about Y. Conversion `Fx → f32` happens only here.
- Pose: `AnimationMap` maps each `Action` (and each move) to a glTF clip;
  playback time is `action_frame / 60`, so a rollback that changes the
  action changes the pose with no stored animation state.
- Camera: side view; centres on the bounding box of living fighters and
  zooms so all are visible, with min/max distance and smoothing. The
  camera is not rollback state.
- Debug (`--debug-hitboxes`): draw hurtboxes and active hitboxes as
  coloured boxes.

## Failure modes

| Failure | Behaviour |
|---------|-----------|
| Invalid character/stage file | Rejected with a field-level error; others still load |
| No valid character | Engine falls back to the built-in default character |
| Character data differs between peers | Session refuses to start; error names the character |
| Desync | Existing sync test / GGRS detection; checksums cover all fighter state |
| Fixed-point overflow | Positions are clamped to the blast zone and velocities to a maximum; debug builds panic on overflow (Rust default) |

## Changes from the source docs

| Source doc | Change | Why |
|------------|--------|-----|
| All | `f32` → `Fx`; `cos`/`sin`/`sqrt` → table / constants | D1 |
| `hit_tracking_system` | `HashSet` + clear every 120 frames → attacker `hit_mask` cleared on attack start | D5 |
| `hit_tracking_system` | `resolve_hits` applied hits without checking overlap | Hits require hitbox/hurtbox overlap and an active frame |
| `frame_data_system` | Fixed `hitstun = 20` | D8 |
| `knockback_combo_system` | Knockback `base + damage × scaling` | Superseded by the DI doc's formula, which includes the move's damage |
| `gamestate_simulation` | Jump on held button; ground is `y = 0` | Press edge (D9); ground is the stage platform |
| `gamestate_simulation` | `GameState` struct with a `Vec<PlayerState>` | ECS components (D3) |
| `ledge_recovery_system` | Ledge timer used as invulnerability but never checked | Hits skip invulnerable fighters |
| `ledge_recovery_system` | Any side input climbs | Only input toward the stage climbs |
| `collision_hitbox_system` | Hitbox hard-coded 1 unit ahead | Hitboxes come from move data and mirror with facing |

## Dependencies

New crate `crates/fighter-sim`: `ecs-core`, `rollback-net`, `serde`,
`serde_json`. No new third-party crates.

## Open questions

1. **D1 fixed point vs. `f32`.** Fixed point is recommended. Keeping `f32`
   is simpler to write but leaves cross-platform determinism unproven.
2. ~~D7 JSON vs. RON for character files.~~ Resolved (2026-12-27): JSON.
3. ~~Boxes or the 3D characters?~~ Resolved (2026-12-14): the N64
   characters (farmer, fisherman) are drawn from Phase B on. They have idle,
   walk, jump and chop clips; hitstun and other attacks need new clips from
   the n64-character pipeline (`documentation/3d/n64-character-skill/`).
