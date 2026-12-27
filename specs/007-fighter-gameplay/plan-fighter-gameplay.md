# Implementation Plan: Core Fighter Gameplay

**Date**: 2026-12-13
**Spec**: [spec-fighter-gameplay.md](spec-fighter-gameplay.md)
**Tasks**: [tasks.md](tasks.md)

## Goal

A deterministic, rollback-safe 2-player platform-fighter match: move, jump,
attack with frame data, hit with knockback and DI, grab ledges, ring out.
Built in small phases; each ends with the workspace checks passing
(`cargo fmt --check`, clippy `-D warnings`, `cargo test --workspace`,
`cargo doc` with `-D warnings`) and, from Phase B on, something visible
when running `engine-core`.

## Current state

| Area | Today | Gap |
|------|-------|-----|
| Rollback | GGRS P2P + local sync test over `ecs_core::World` | None. Fighter components plug in through the registry |
| Input | `u32` buttons; bits UP, DOWN, LEFT, RIGHT, FIRE | No jump bit; no press-edge detection |
| Movement | `movement_system`: top-down WASD on X/Z, `f32` | Replaced by fighter movement on X/Y in `Fx` |
| Combat | None | Everything in spec 007 |
| Render state | `SkeletalMeshComponent`, `AnimatorComponent` in the rollback world, checksummed | Move to a presentation store (D4) |
| Camera | Orbit / follow / first person | Side camera with dynamic zoom |
| Mods | Asset overlay; manifests | Character/stage data files + validation |

## Phases

### Phase A: Foundations (S)

1. `crates/fighter-sim` crate, workspace member, `#![forbid(unsafe_code)]`.
2. `Fx` (Q16.16): add, sub, mul, div with rounding toward zero, `from_int`,
   `from_ratio`, `to_f32` (presentation only), `StableHash`; overflow
   checked in debug. `Vec2Fx`.
3. `sin_deg`/`cos_deg` from a 360-entry literal table (generated once by a
   script checked into `scripts/`, not at build time). `Aabb` with
   `overlaps` and `mirrored(facing)`.
4. Input: `INPUT_JUMP = 1 << 5`, rename `INPUT_FIRE` → `INPUT_ATTACK`
   (keep a deprecated alias), `pressed(buttons, prev)`. Keyboard mapping in
   engine-core: arrows/WASD move, Space jumps, J attacks.

Tests: `Fx` arithmetic against exact rationals, table symmetry
(`sin(90) == 1`, `sin(180 - a) == sin(a)`), AABB overlap edge cases.

### Phase B: Movement and stage (M)

1. `Fighter`, `MatchState` components; register them for rollback with
   checksums.
2. A built-in default character and stage in code (data files come in
   Phase F), so B–E can be played without a loader.
3. Systems: input, movement (walk, air control, jump, double jump, gravity,
   max fall speed, facing), stage collision (land, side push-out).
4. engine-core `--fighter` mode: spawn 2 fighters; render them as boxes at
   `(x, y, 0)`; fixed side camera. Player 2 on a second key set for local
   play. The existing demo stays the default until Phase G.

Tests: falls and lands on the platform; jump height from
`jump_velocity`/`gravity`; one double jump; no jump while held (D9);
walking off the edge leaves the ground.

### Phase C: Frame data and actions (S)

1. `Action` state machine and `action_frame`; `MoveDef` (startup / active /
   recovery); built-in default character gets a jab, a forward attack and
   an up-air.
2. Attack start on press from Idle/Walk/Airborne; move chosen from stick
   direction and grounded state; no movement input during ground attacks.
3. Landing during an aerial cancels it into a short landing lag.

Tests: total duration = startup + active + recovery; active window
boundaries; no attack while in hitstun; attack id increments.

### Phase D: Hits, knockback, DI (M)

1. Hurtboxes from `CharacterDef`; hitboxes from `HitboxDef`, mirrored by
   facing, live only in their frame range.
2. Two-pass hit resolution (decide against the frame's start state, then
   apply), `hit_mask` per attack, invulnerability check.
3. Damage, knockback (`base + (damage × scaling) × weight_factor`), angle
   from the table, DI from the stick, hitstun from knockback, combo counter.
4. `--debug-hitboxes` draw.

Tests: one hit per attack per target even when overlapping for every
active frame; trade (both hit on the same frame) resolves identically when
player order is swapped; knockback grows with damage; DI changes the
trajectory but not the knockback magnitude by more than `di_strength`;
invulnerable targets are not hit.

### Phase E: Ledges, blast zones, match flow (S)

1. Ledge grab range, snap, invulnerability, one fighter per ledge, ledge
   jump and climb (toward stage only), regrab cooldown.
2. Blast zones → stock loss → respawn with invulnerability; `Defeated`;
   `MatchPhase` (countdown, playing, finished with winner).
3. HUD text: damage % and stocks per player (existing debug-text path).

Tests: knocked past the blast zone loses a stock; last stock → defeated →
match finished; two fighters can't hold the same ledge; ledge invulnerability
blocks hits.

### Phase F: Data-driven characters and stages (M)

1. JSON schema for `CharacterDef`, `StageDef` and rules constants; serde
   types with decimal fields converted to `Fx` at load.
2. Validation (spec §Validation) with field-level errors.
3. Load characters/stages from `assets/characters/`, `assets/stages/` and
   from mods through the existing asset overlay; the built-in default is the
   fallback.
4. Session handshake: peers compare a `StableHash` of the loaded
   definitions; mismatch refuses to start.

Tests: the built-in default round-trips through JSON; each validation rule
has a failing fixture; a mod-provided character overrides by name through
the overlay.

### Phase G: Presentation (M)

1. Move `SkeletalMeshComponent` and `AnimatorComponent` out of the rollback
   world into an engine-core presentation store keyed by entity; unregister
   them from the rollback registry (D4).
2. Pose from `(action, action_frame)` through `AnimationMap`; facing
   rotates the model.
3. Side camera with dynamic zoom (bounding box of living fighters,
   min/max distance, smoothing).
4. `--fighter` becomes the default mode; the old demo stays behind a flag
   or is removed (decide then).

Tests: rolling back a frame changes the shown pose without any saved
animation state; camera keeps all fighters inside the view for a set of
fighter positions.

### Phase H: Determinism verification (S)

1. Property test: random input sequences for 2–4 players over 600 frames;
   run twice → identical checksums each frame.
2. Sync test with check distance 7 over random inputs: no desync.
3. Two-peer GGRS test with in-memory sockets and artificial delay
   (also closes spec 001 T020): both peers end with the same checksum and
   GGRS reports rollbacks.

## Order of execution

```
A ──► B ──► C ──► D ──► E
            │           │
            └──► F ◄────┘  (F can start after C; needs D/E types to finish)
B ──► G (camera, render) ; G.1 can start any time
D, E ──► H
```

## Estimated effort

| Phase | Size | New tests (approx.) |
|-------|------|---------------------|
| A | S | 15 |
| B | M | 10 |
| C | S | 8 |
| D | M | 12 |
| E | S | 8 |
| F | M | 15 |
| G | M | 5 |
| H | S | 3 |

## Risks

| Risk | Mitigation |
|------|------------|
| Fixed-point precision (Q16.16 resolution 1.5e-5, range ±32768) | Stage units ~1 m; blast zones within ±500; clamp velocities |
| Feel tuning takes iteration | All constants in data files; reload on restart |
| Few animation clips (idle, walk, jump, chop) | Phase B already maps idle / walk / jump / landing; new clips (hitstun, more attacks) come from the n64-character pipeline, and missing ones fall back to idle |
| ECS iteration order affects results | Systems collect fighters and sort by `player` before acting |
| Scope creep (shields, grabs, specials) | Listed out of scope in the spec; separate spec later |

## References

- GDD and source docs listed at the top of the spec
- Melee mechanics reference (rules only, restated in the spec; no code or data copied): [doldecomp/melee](https://github.com/doldecomp/melee), `src/melee/ft/` and `src/melee/mp/mpcoll.c`
- Existing rollback stack: `crates/rollback-net/src/{ggrs_session,simulation,registry,schedule}.rs`
- ECS snapshot and checksum: `crates/ecs-core/src/{snapshot,hash}.rs`
