# Spec: Core Fighter Gameplay

**Date**: 2026-12-13
**Plan**: [plan-fighter-gameplay.md](plan-fighter-gameplay.md)
**Tasks**: [tasks.md](tasks.md)
**Status**: Draft (not implemented). Decisions D1 and D7 await approval.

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
| D7 | Character files are JSON (proposed; needs approval), loaded with `serde_json`, which is already a workspace dependency. Decimal values are converted to `Fx` once, at load. | GDD §5.2 allows `.ron` or `.json`; JSON matches `mod.json` and adds no dependency. |
| D8 | Hitstun = `knockback × hitstun_factor` (DI doc), replacing the frame-data doc's fixed 20 frames. | One rule for all moves; stronger hits stun longer. |
| D9 | Jump and attack trigger on the **press** edge. Last frame's buttons are part of the fighter state. | Holding a button must not repeat jumps; edge detection must be rolled back with everything else. |
| D10 | Up to 4 fighters; the `u8` hit mask allows 8 later (GDD §3.1). | |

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

- Shields, grabs, throws, special moves, fast fall, items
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
4. **Stage collision**: land on the platform top when falling through it
   (grounded, jumps reset); push out of the platform sides.
5. **Ledges**: a falling, airborne fighter within range of a free ledge
   grabs it (snap, zero velocity, `invulnerable = ledge_invuln_frames`).
   On the ledge: jump press → jump; toward-stage press → climb.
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

Tuning constants (`ledge_invuln_frames`, `hitstun_factor`, `di_strength`,
grab range) live in the stage/rules file, not in code.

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
2. **D7 JSON vs. RON** for character files.
3. ~~Boxes or the 3D characters?~~ Resolved (2026-12-14): the N64
   characters (farmer, fisherman) are drawn from Phase B on. They have idle,
   walk, jump and chop clips; hitstun and other attacks need new clips from
   the n64-character pipeline (`documentation/3d/n64-character-skill/`).
