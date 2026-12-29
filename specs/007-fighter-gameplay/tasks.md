# Tasks: Core Fighter Gameplay

**Format**: `T-NNN [Phase] [007] Description (File) → Deps`
**Decisions**: D1 fixed point approved and implemented (2026-12-14); open question 3 resolved: N64 characters from Phase B; D11 Melee-style ECB approved and implemented (2026-12-15); D12 run / walk modifier (2026-12-15); D7 JSON implemented (2026-12-27).
**Status**: `[x]` done · `[~]` partial · `[ ]` not started
**Spec**: [spec-fighter-gameplay.md](spec-fighter-gameplay.md) · **Plan**: [plan-fighter-gameplay.md](plan-fighter-gameplay.md)

---

## Phase A: Foundations

- [x] T-601 [A] [007] Create `crates/fighter-sim` crate, workspace member, `#![forbid(unsafe_code)]` (`crates/fighter-sim/`) → —
- [x] T-602 [A] [007] `Fx` Q16.16 + `Vec2Fx`, arithmetic, `StableHash` (`fighter-sim/src/fx.rs`) → T-601
- [x] T-603 [A] [007] `sin_deg`/`cos_deg` literal table + generator script; `Aabb::overlaps`/`mirrored` (`fighter-sim/src/math.rs`, `scripts/gen_trig_table.py`) → T-602
- [x] T-604 [A] [007] `INPUT_JUMP`, `INPUT_ATTACK` (alias `INPUT_FIRE`), `pressed()`; keyboard mapping for 2 local players (`rollback-net/src/input.rs`, `engine-core/src/main.rs`) → —
  - P1: WASD, K = jump, J = attack. P2 (`--fighter`): arrows, Right Ctrl = jump, Right Shift = attack (outside fighter mode the arrows stay on the demo camera). Gamepads: one per player in connection order; south = jump, west = attack (SDL3, `engine-core/src/platform/`).

## Phase B: Movement and stage

- [x] T-611 [B] [007] `Fighter`, `MatchState` components, rollback registration + checksums (`fighter-sim/src/state.rs`) → T-602
- [x] T-612 [B] [007] Built-in default character + stage definitions (`fighter-sim/src/defaults.rs`) → T-611
- [x] T-613 [B] [007] Input + movement systems: walk, air control, jump, double jump, gravity, facing (`fighter-sim/src/movement.rs`) → T-604, T-612
- [x] T-614 [B] [007] Stage collision: landing, side push-out (`fighter-sim/src/stage.rs`) → T-613
- [x] T-615 [B] [007] engine-core `--fighter` mode: spawn 2 fighters, box rendering at (x, y, 0), side camera (`engine-core/src/main.rs`, `args.rs`) → T-614
  - Drawn with the N64 characters (farmer = P1, fisherman = P2) on a vertex-coloured platform instead of boxes, from a separate view world rebuilt every frame (an early part of D4 / T-661–T-662: idle, walk, jump and landing poses from fighter state). `engine-core/src/fighter_mode.rs`.
  - Phase B notes: fighters pass through each other (no body blocking); leaving the blast zone respawns at the spawn point until stocks arrive in T-642.
- [x] T-616 [B] [007] Melee-style ECB (D11): diamond in `Fighter`, ground/air shapes, swept landing with the bottom point, walls with the side points, ceilings with the top point, edges by the bottom point (`fighter-sim/src/ecb.rs`, `stage.rs`) → T-614
- [x] T-617 [B] [007] Solid and pass-through platforms, drop-through on down press with the ECB lock; default stage gets three pass-through platforms (`fighter-sim/src/stage.rs`, `defaults.rs`) → T-616
- [x] T-618 [B] [007] `--fighter`: draw every platform; `--debug-ecb` draws each fighter's ECB diamond (`engine-core/src/fighter_mode.rs`) → T-617
- [x] T-619 [B] [007] Run and walk (D12): `run_speed`, `INPUT_WALK` (keys, light stick tilt, left shoulder), running-jump momentum; run clip (`animations/run.json`) added to both characters; walk/run playback matched to ground speed by stride length (`fighter-sim/src/movement.rs`, `engine-core/src/platform/mapping.rs`, `engine-core/src/fighter_mode.rs`) → T-613

## Phase C: Frame data and actions

- [x] T-621 [C] [007] `Action` state machine, `MoveDef` startup/active/recovery (`fighter-sim/src/action.rs`, `attack.rs`) → T-611
  - Default moves: `jab` 3/3/10, `forward_attack` 10/4/18, `up_air` 5/4/15 (landing lag 8). Hitboxes join `MoveDef` in T-631.
- [x] T-622 [C] [007] Attack start on press; move selection from stick + grounded; landing lag (`fighter-sim/src/attack.rs`, `movement.rs`, `stage.rs`) → T-621, T-613
  - Added later: `down_attack` 6/4/14, `neutral_air` 4/10/12 (lag 6, both sides, weak after 3 frames), `forward_air` 8/4/18 (lag 12). Attack with down on the same frame doesn't drop through a thin platform.
  - Then `up_attack` 5/5/16, `back_air` 7/4/17 (lag 10) and `down_air` 9/5/18 (lag 14), so every direction has a move.
  - Drawn with new `jab` and `up_air` clips and the existing `chop`, retimed to the frame data from their `hit` and `cancel_window` events (`engine-core/src/fighter_mode.rs`).
- [ ] T-623 [C] [007] Per-frame ECB for actions (D11): bake each clip's ECB from the bounding box of a fixed bone set (Melee uses six), padded to a minimum size and with the bottom clamped at ≥ 0, at 60 fps into `MoveDef::ecb` (offline tool, `Fx` output) → T-621, T-616
- [x] T-624 [C] [007] ECB fixes from the Melee reference: airborne bottom never below the position; lock freezes only the bottom point; leaving the ground (jump, walk/run off, drop) freezes the bottom for 10 frames; drop-through ignores that platform instead of a negative bottom (`fighter-sim/src/stage.rs`, `ecb.rs`) → T-616
- [x] T-625 [C] [007] Jumpsquat (`jumpsquat_frames`), short hop on release (`hop_velocity`), jump horizontal = ground × carry-over + stick boost, capped; double jump replaces horizontal speed (`fighter-sim/src/action.rs`, `movement.rs`) → T-621
- [x] T-626 [C] [007] Air physics: fast fall on a down press after the apex (`fast_fall_speed`); drift decays by `air_friction` above max and with no input; clamp to max air speed when the jump animation ends; fall speed retuned to ~0.75 × jump speed (`fighter-sim/src/movement.rs`) → T-621
- [x] T-627 [C] [007] Ground states: dash (initial speed, `dash_frames`, reverse = dash dance) → run; run brake skid with `traction`; turn; walk accelerates with traction (`fighter-sim/src/action.rs`) → T-621
- [x] T-628 [C] [007] Teeter: walking stops at platform edges; dash/run fall off (`fighter-sim/src/stage.rs`) → T-627
- [x] T-629 [C] [007] Landing lag (`landing_lag_frames`) with traction slide (`fighter-sim/src/action.rs`) → T-621

## Phase D: Hits, knockback, DI

- [x] T-631 [D] [007] Hurtboxes and frame-ranged, facing-mirrored hitboxes (`fighter-sim/src/combat.rs`) → T-603, T-621
- [x] T-632 [D] [007] Two-pass hit resolution, `hit_mask`, invulnerability (`fighter-sim/src/combat.rs`) → T-631
- [x] T-633 [D] [007] Damage, knockback, angle, DI, hitstun, combo counter (`fighter-sim/src/combat.rs`) → T-632
  - Also hitlag, invulnerability after a respawn, and the `hurt` clip. Combos count hits on a target still in hitstun, so there is no combo timer.
- [x] T-634 [D] [007] `--debug-hitboxes` draw (`engine-core/src/`) → T-631, T-615
- [x] T-635 [D] [007] Shield, shield break, spot dodge, roll, air dodge (`fighter-sim/src/defense.rs`); bubble drawn with the shader's `MODE_BUBBLE` → T-634
- [x] T-636 [D] [007] Grab, pummel, four throws, breaking free (`fighter-sim/src/grab.rs`); eleven clips → T-635

## Phase E: Ledges, blast zones, match flow

- [x] T-641 [E] [007] Ledge grab, invulnerability, ledge jump/climb, regrab cooldown (`fighter-sim/src/ledge.rs`) → T-614
  - Tuning is in `LedgeDef`. Clips `ledge_hang` and `ledge_climb`; their hands were solved for `hang_out` / `hang_down`, so changing those means solving again.
- [x] T-645 [E] [007] Ledge attack (`MoveInput::Ledge`) and ledge roll → T-641, T-635
  - Clips `ledge_attack` and `ledge_roll` share the climb's first 16 frames.
- [x] T-642 [E] [007] Blast zones, stocks, respawn, `MatchPhase` + winner (`fighter-sim/src/match_flow.rs`) → T-633
  - 3 stocks (`MatchRules`); after the end, attack or jump starts a rematch once 60 frames have passed. A 135-frame countdown (`MatchPhase::Countdown`) comes before each match; a direction held at "GO!" dashes. With one fighter there is no countdown and stocks aren't counted.
- [x] T-643 [E] [007] HUD: damage % and stocks (`engine-core/src/hud.rs`) → T-642
  - The renderer's ImGui overlay, off until now, is drawn again: it follows swapchain changes and has buffers per frame in flight. F3 shows the debug window.

## Phase F: Data-driven characters and stages

- [x] T-651 [F] [007] JSON schema + serde types, decimal → `Fx` at load (`fighter-sim/src/data.rs`) → T-622, T-633
  - The files' fields are the structs' fields; unknown or missing ones are errors. `cargo run -p fighter-sim --example dump` prints the built-in character (`-- stage`: stage) as a file. `Rules::characters` has one character per player.
- [x] T-652 [F] [007] Validation with field-level errors (`fighter-sim/src/validate.rs`) → T-651
- [x] T-653 [F] [007] Load from `assets/characters`, `assets/stages` and mods via the overlay; default fallback (`engine-core/src/fighter_data.rs`) → T-652
  - `--stage <name>` picks the stage. Which characters are played is still fixed (farmer, fisherman). Fixed on the way: `resolve_asset` preferred the mod with the lowest priority.
- [x] T-654 [F] [007] Session check: peers compare a hash of loaded definitions (`fighter-sim/src/data.rs`, `state.rs`) → T-653
  - `MatchState::rules_hash` is in the state checksum, so GGRS's desync detection compares it; no extra message. `fighter-sim/tests/online.rs` plays two peers over in-memory sockets with equal and with different files. Still to do once `--fighter` can be played online: a message that says the files differ, instead of a general desync.

## Phase G: Presentation

- [ ] T-661 [G] [007] Move `SkeletalMeshComponent`/`AnimatorComponent` out of the rollback world into a presentation store (`engine-core/src/`) → —
- [ ] T-662 [G] [007] Pose from `(action, action_frame)` via `AnimationMap`; facing rotation (`engine-core/src/`) → T-661, T-621
- [x] T-663 [G] [007] Side camera with dynamic zoom (`engine-core/src/fight_camera.rs`) → T-615
  - Frames the fighters still in the match above the match display, stops 1 to 1.5 m short of the blast zone, and glides after a respawn.
- [ ] T-664 [G] [007] Make `--fighter` the default mode; decide fate of the old demo (`engine-core/src/main.rs`) → T-662, T-663

## Phase H: Determinism verification

- [x] T-671 [H] [007] Property test: random inputs, 2–4 players, 600 frames, run twice → identical checksums (`fighter-sim/tests/determinism.rs`) → T-642
  - Also checks that no fighter gets into an impossible state (stuck, inside the stage, standing on nothing, half a hold) and that random players reach every action. Found and fixed: drifting into the stage past its corners, and a fighter freed in mid-throw standing in the air.
- [x] T-672 [H] [007] Sync test with check distance 7 over random inputs (`fighter-sim/tests/`) → T-671
- [x] T-673 [H] [007] Two-peer GGRS test, in-memory sockets, artificial delay (closes spec 001 T020) (`fighter-sim/tests/online.rs`) → T-642
  - Uses `GgrsGameSession` with delay, jitter and 15 % loss; both peers must end exactly like a match played without a network. Open: `GgrsGameSession::new_p2p` (used by `--matchbox`) never adds the players, so it always fails; `from_p2p` takes a session that has them.
