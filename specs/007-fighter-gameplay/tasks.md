# Tasks: Core Fighter Gameplay

**Format**: `T-NNN [Phase] [007] Description (File) → Deps`
**Decisions**: D1 fixed point approved and implemented (2026-12-14); open question 3 resolved: N64 characters from Phase B; D7 (JSON) still open, needed by Phase F.
**Status**: `[x]` done · `[~]` partial · `[ ]` not started
**Spec**: [spec-fighter-gameplay.md](spec-fighter-gameplay.md) · **Plan**: [plan-fighter-gameplay.md](plan-fighter-gameplay.md)

---

## Phase A: Foundations

- [x] T-601 [A] [007] Create `crates/fighter-sim` crate, workspace member, `#![forbid(unsafe_code)]` (`crates/fighter-sim/`) → —
- [x] T-602 [A] [007] `Fx` Q16.16 + `Vec2Fx`, arithmetic, `StableHash` (`fighter-sim/src/fx.rs`) → T-601
- [x] T-603 [A] [007] `sin_deg`/`cos_deg` literal table + generator script; `Aabb::overlaps`/`mirrored` (`fighter-sim/src/math.rs`, `scripts/gen_trig_table.py`) → T-602
- [x] T-604 [A] [007] `INPUT_JUMP`, `INPUT_ATTACK` (alias `INPUT_FIRE`), `pressed()`; keyboard mapping for 2 local players (`rollback-net/src/input.rs`, `engine-core/src/main.rs`) → —
  - P1: WASD, Space = jump, J = attack. P2 (`--fighter`): arrows, Right Ctrl = jump, Right Shift = attack (outside fighter mode the arrows stay on the demo camera). Gamepads: one per player in connection order; south = jump, west = attack (SDL3, `engine-core/src/platform/`).

## Phase B: Movement and stage

- [x] T-611 [B] [007] `Fighter`, `MatchState` components, rollback registration + checksums (`fighter-sim/src/state.rs`) → T-602
- [x] T-612 [B] [007] Built-in default character + stage definitions (`fighter-sim/src/defaults.rs`) → T-611
- [x] T-613 [B] [007] Input + movement systems: walk, air control, jump, double jump, gravity, facing (`fighter-sim/src/movement.rs`) → T-604, T-612
- [x] T-614 [B] [007] Stage collision: landing, side push-out (`fighter-sim/src/stage.rs`) → T-613
- [x] T-615 [B] [007] engine-core `--fighter` mode: spawn 2 fighters, box rendering at (x, y, 0), side camera (`engine-core/src/main.rs`, `args.rs`) → T-614
  - Drawn with the N64 characters (farmer = P1, fisherman = P2) on a vertex-coloured platform instead of boxes, from a separate view world rebuilt every frame (an early part of D4 / T-661–T-662: idle, walk, jump and landing poses from fighter state). `engine-core/src/fighter_mode.rs`.
  - Phase B notes: fighters pass through each other (no body blocking); leaving the blast zone respawns at the spawn point until stocks arrive in T-642.

## Phase C: Frame data and actions

- [ ] T-621 [C] [007] `Action` state machine, `MoveDef` startup/active/recovery (`fighter-sim/src/action.rs`) → T-611
- [ ] T-622 [C] [007] Attack start on press; move selection from stick + grounded; landing lag (`fighter-sim/src/action.rs`) → T-621, T-613

## Phase D: Hits, knockback, DI

- [ ] T-631 [D] [007] Hurtboxes and frame-ranged, facing-mirrored hitboxes (`fighter-sim/src/combat.rs`) → T-603, T-621
- [ ] T-632 [D] [007] Two-pass hit resolution, `hit_mask`, invulnerability (`fighter-sim/src/combat.rs`) → T-631
- [ ] T-633 [D] [007] Damage, knockback, angle, DI, hitstun, combo counter (`fighter-sim/src/combat.rs`) → T-632
- [ ] T-634 [D] [007] `--debug-hitboxes` draw (`engine-core/src/`) → T-631, T-615

## Phase E: Ledges, blast zones, match flow

- [ ] T-641 [E] [007] Ledge grab, invulnerability, ledge jump/climb, regrab cooldown (`fighter-sim/src/ledge.rs`) → T-614
- [ ] T-642 [E] [007] Blast zones, stocks, respawn, `MatchPhase` + winner (`fighter-sim/src/match_flow.rs`) → T-633
- [ ] T-643 [E] [007] HUD: damage % and stocks (`engine-core/src/`) → T-642

## Phase F: Data-driven characters and stages

- [ ] T-651 [F] [007] JSON schema + serde types, decimal → `Fx` at load (`fighter-sim/src/data.rs`) → T-622, T-633
- [ ] T-652 [F] [007] Validation with field-level errors (`fighter-sim/src/validate.rs`) → T-651
- [ ] T-653 [F] [007] Load from `assets/characters`, `assets/stages` and mods via the overlay; default fallback (`engine-core/src/`) → T-652
- [ ] T-654 [F] [007] Session check: peers compare a hash of loaded definitions (`engine-core/src/`, `rollback-net/`) → T-653

## Phase G: Presentation

- [ ] T-661 [G] [007] Move `SkeletalMeshComponent`/`AnimatorComponent` out of the rollback world into a presentation store (`engine-core/src/`) → —
- [ ] T-662 [G] [007] Pose from `(action, action_frame)` via `AnimationMap`; facing rotation (`engine-core/src/`) → T-661, T-621
- [ ] T-663 [G] [007] Side camera with dynamic zoom (`engine-core/src/systems.rs`) → T-615
- [ ] T-664 [G] [007] Make `--fighter` the default mode; decide fate of the old demo (`engine-core/src/main.rs`) → T-662, T-663

## Phase H: Determinism verification

- [ ] T-671 [H] [007] Property test: random inputs, 2–4 players, 600 frames, run twice → identical checksums (`fighter-sim/tests/determinism.rs`) → T-642
- [ ] T-672 [H] [007] Sync test with check distance 7 over random inputs (`fighter-sim/tests/`) → T-671
- [ ] T-673 [H] [007] Two-peer GGRS test, in-memory sockets, artificial delay (closes spec 001 T020) (`rollback-net/tests/`) → T-642
