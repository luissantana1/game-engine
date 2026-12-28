//! Movement: the Melee-style state machine of spec 007 ("Melee reference").
//! Ground: idle, walk, dash (dash dance), run, run brake, run turn,
//! jumpsquat, landing lag; air: jump, fall, double jump, drift with air
//! friction, fast fall. Attacks ([`crate::attack`]) start and end here too.
//! Edges and platforms are in [`crate::stage`].

use rollback_net::input::{
    INPUT_ATTACK, INPUT_DOWN_FLICK, INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT, INPUT_SHIELD, INPUT_WALK,
};

use crate::action::Action;
use crate::attack;
use crate::defaults::CharacterDef;
use crate::defense;
use crate::fx::Fx;
use crate::grab;
use crate::math::Facing;
use crate::state::Fighter;

/// −1, 0 or +1 from the left/right buttons (both held = 0).
pub fn horizontal(buttons: u32) -> i32 {
    let left = buttons & INPUT_LEFT as u32 != 0;
    let right = buttons & INPUT_RIGHT as u32 != 0;
    right as i32 - left as i32
}

/// Frames left and right may both be held before they cancel out: a
/// keyboard player rolling from one key to the other overlaps them briefly.
pub const KEY_ROLL_FRAMES: u8 = 3;

/// The direction to use this frame. Left and right both held is neutral,
/// except during its first [`KEY_ROLL_FRAMES`] frames (a key roll), where
/// the one pressed newest wins. `both_frames` counts how long both have
/// been held, including this frame.
pub fn resolve_dir(buttons: u32, pressed: u32, last: i8, both_frames: u8) -> i32 {
    let both = (INPUT_LEFT | INPUT_RIGHT) as u32;
    if buttons & both != both {
        return horizontal(buttons);
    }
    if both_frames > KEY_ROLL_FRAMES {
        return 0;
    }
    match horizontal(pressed & both) {
        0 => last as i32,
        newest => newest,
    }
}

/// Move `value` toward `target` by at most `step`.
fn approach(value: Fx, target: Fx, step: Fx) -> Fx {
    if value < target {
        (value + step).min(target)
    } else {
        (value - step).max(target)
    }
}

fn facing_of(dir: i32) -> Facing {
    if dir < 0 { Facing::Left } else { Facing::Right }
}

/// `Fighter::down_flick_frames` when down isn't held or was used up.
pub const USED_UP: u8 = u8::MAX;

/// Count frames since down was flicked, while it stays held.
fn track_down_flick(f: &mut Fighter, buttons: u32, pressed: u32) {
    let flick = INPUT_DOWN_FLICK as u32;
    f.down_flick_frames = if buttons & flick == 0 {
        USED_UP
    } else if pressed & flick != 0 {
        0
    } else {
        f.down_flick_frames.saturating_add(1)
    };
}

/// The down flick during hitlag: nothing ages while time stands still, but
/// a new flick is noticed and a release forgets it.
pub(crate) fn hold_down_flick(f: &mut Fighter, buttons: u32, pressed: u32) {
    let flick = INPUT_DOWN_FLICK as u32;
    if buttons & flick == 0 {
        f.down_flick_frames = USED_UP;
    } else if pressed & flick != 0 {
        f.down_flick_frames = 0;
    }
}

/// Keep up with the held buttons during states that handle them on their
/// own, so nothing held reads as new afterwards.
pub(crate) fn track(f: &mut Fighter, buttons: u32, pressed: u32) {
    hold_down_flick(f, buttons, pressed);
    f.last_dir = horizontal(buttons) as i8;
}

/// Start `action` (its frame counter restarts at 0).
pub fn set_action(f: &mut Fighter, action: Action) {
    f.action = action;
    f.action_frame = 0;
}

/// Start falling. As in Melee, horizontal speed is clamped to air speed:
/// momentum from a running jump lasts until the jump state ends. Speed from
/// being launched is kept: only drag and drift wear
/// it down, so an attack can't be used to stop dead.
pub fn enter_fall(f: &mut Fighter, c: &CharacterDef) {
    set_action(f, Action::Fall);
    if !faster_than_moving(f, c) {
        f.velocity.x = f.velocity.x.max(-c.air_speed).min(c.air_speed);
    }
}

/// Going sideways faster than any run or jump: only a launch does that.
fn faster_than_moving(f: &Fighter, c: &CharacterDef) -> bool {
    f.velocity.x.abs() > c.run_speed.max(c.jump_max_speed)
}

/// Being launched: gravity and drag only, or a slide on the ground.
fn hitstun(f: &mut Fighter, c: &CharacterDef) {
    f.hitstun -= 1;
    if f.grounded {
        friction(f, c);
    } else {
        f.velocity.y = (f.velocity.y - c.gravity).max(-c.max_fall_speed);
        f.velocity.x = approach(f.velocity.x, Fx::ZERO, c.launch_drag);
    }
}

/// Ground friction. During the jumpsquat and landing lag it is doubled
/// above walking speed, as in Melee (that slide is what wavedashes ride).
fn friction(f: &mut Fighter, c: &CharacterDef) {
    let doubled = matches!(f.action, Action::JumpSquat | Action::Landing)
        && f.velocity.x.abs() > c.walk_speed;
    let t = if doubled { c.traction * 2 } else { c.traction };
    f.velocity.x = approach(f.velocity.x, Fx::ZERO, t);
}

/// Accelerate toward `target`; above it in the same direction, slow by
/// traction instead of snapping down.
fn accelerate(f: &mut Fighter, target: Fx, accel: Fx, c: &CharacterDef) {
    let v = f.velocity.x;
    if v.signum() == target.signum() && v.abs() > target.abs() {
        f.velocity.x = approach(v, target, c.traction);
    } else {
        f.velocity.x = approach(v, target, accel);
    }
}

fn start_dash(f: &mut Fighter, dir: i32, c: &CharacterDef) {
    f.facing = facing_of(dir);
    set_action(f, Action::Dash);
    f.velocity.x = c.dash_speed * dir;
}

fn liftoff(f: &mut Fighter, dir: i32, jump_held: bool, c: &CharacterDef) {
    let vx = f.velocity.x * c.jump_carry + c.jump_boost * dir;
    f.velocity.x = vx.max(-c.jump_max_speed).min(c.jump_max_speed);
    f.velocity.y = if jump_held {
        c.jump_velocity
    } else {
        c.hop_velocity
    };
    f.grounded = false;
    f.jumps_left = c.max_jumps.saturating_sub(1);
    f.ecb_lock = c.airborne_lock_frames;
    f.fast_falling = false;
    f.down_flick_frames = USED_UP; // as in Melee: a jump uses up the flick
    set_action(f, Action::Jump);
}

/// Remember a press made during landing lag. The newest wins: an attack
/// replaces a jump (and the reverse), a direction replaces the other one.
fn remember_landing_press(f: &mut Fighter, pressed: u32) {
    const DIRECTIONS: u32 = (INPUT_LEFT | INPUT_RIGHT) as u32;
    const ACTIONS: u32 = (INPUT_ATTACK | INPUT_JUMP) as u32;
    for group in [DIRECTIONS, ACTIONS] {
        if pressed & group != 0 {
            f.queued_presses = f.queued_presses & !group | pressed & group;
        }
    }
}

fn ground(f: &mut Fighter, dir: i32, buttons: u32, mut pressed: u32, c: &CharacterDef) {
    let walk = buttons & INPUT_WALK as u32 != 0;
    let face = f.facing.sign();
    let forward = dir != 0 && dir == face;
    let back = dir != 0 && dir == -face;

    match f.action {
        Action::Landing => {
            remember_landing_press(f, pressed);
            if f.action_frame < f.landing_lag {
                friction(f, c);
                return;
            }
            // Over: free to act on this very frame, also on a press made
            // during the lag.
            pressed |= std::mem::take(&mut f.queued_presses);
            set_action(f, Action::Idle);
        }
        Action::JumpSquat => {
            if f.action_frame >= c.jumpsquat_frames {
                liftoff(f, dir, buttons & INPUT_JUMP as u32 != 0, c);
            } else {
                friction(f, c);
            }
            return;
        }
        Action::Grab | Action::GrabRelease => {
            let frames = match f.action {
                Action::Grab => c.grab.total(),
                _ => c.grab.release_frames,
            };
            if f.action_frame < frames {
                friction(f, c);
                return;
            }
            set_action(f, Action::Idle);
        }
        Action::Attack { .. } => {
            if !attack::finished(f, c) {
                friction(f, c);
                return;
            }
            // Over: free to act on this very frame.
            set_action(f, Action::Idle);
        }
        _ => {}
    }

    match defense::ground(f, buttons, pressed, c) {
        defense::Next::Busy => {
            if f.action != Action::Roll {
                friction(f, c);
            }
            return;
        }
        defense::Next::Free | defense::Next::Other => {}
    }

    // Attack with the shield button down grabs.
    let has = |b: u16| pressed & b as u32 != 0;
    if has(INPUT_ATTACK) && buttons & INPUT_SHIELD as u32 != 0 {
        if dir != 0 {
            f.facing = facing_of(dir);
        }
        grab::start(f);
        friction(f, c);
        return;
    }

    // Attacks win over a jump pressed on the same frame.
    if pressed & INPUT_ATTACK as u32 != 0 && attack::start(f, dir, buttons, c) {
        friction(f, c);
        return;
    }

    if pressed & INPUT_JUMP as u32 != 0 {
        set_action(f, Action::JumpSquat);
        friction(f, c);
        return;
    }

    // Held, not pressed: a shield held through a landing comes up.
    if buttons & INPUT_SHIELD as u32 != 0 {
        set_action(f, Action::Shield);
        // A direction pressed together with it dodges at once.
        defense::ground(f, buttons, pressed, c);
        friction(f, c);
        return;
    }

    match f.action {
        Action::Dash => {
            let ended = f.action_frame >= c.dash_frames;
            if back && (ended || f.action_frame <= c.dash_reverse_frames) {
                // Early: dash dance. At the end: dash back.
                start_dash(f, dir, c);
                return;
            }
            if ended {
                let next = if forward && !walk {
                    Action::Run
                } else {
                    Action::Idle
                };
                set_action(f, next);
            }
            if forward && f.action != Action::Idle {
                accelerate(f, c.run_speed * face, c.run_accel, c);
            } else {
                friction(f, c);
            }
        }
        Action::Run => {
            if forward && !walk {
                accelerate(f, c.run_speed * face, c.run_accel, c);
            } else {
                set_action(
                    f,
                    if back {
                        Action::RunTurn
                    } else {
                        Action::RunBrake
                    },
                );
                friction(f, c);
            }
        }
        Action::RunBrake => {
            friction(f, c);
            if f.action_frame >= c.run_brake_frames {
                // Skid over: stand (a held direction dashes next frame).
                set_action(f, Action::Idle);
            } else if back {
                // As in Melee, the turn continues the skid from the brake's
                // frame rather than starting a new one.
                f.action = Action::RunTurn;
            }
        }
        Action::RunTurn => {
            // Skid to a stop, then speed up the other way.
            if f.velocity.x.signum() == Fx::from_int(face) {
                friction(f, c);
            } else {
                f.velocity.x = approach(f.velocity.x, c.run_speed * -face, c.run_accel);
            }
            if f.action_frame >= c.run_turn_frames {
                f.facing = f.facing.flipped();
                let face = f.facing.sign();
                if dir == face && !walk {
                    set_action(f, Action::Run);
                } else {
                    // Still the same skid: keep its frame count, so the
                    // brake ends with it instead of skidding again.
                    f.action = Action::RunBrake;
                }
            }
        }
        // Idle, Walk, Teeter.
        _ => {
            if dir == 0 {
                friction(f, c);
                if f.action == Action::Walk {
                    set_action(f, Action::Idle);
                }
            } else if !walk && horizontal(pressed) == dir {
                // A fresh press is a flick: dash. (On a stick, a slow push
                // passes through the light-tilt walk zone first.)
                start_dash(f, dir, c);
            } else {
                // The walk modifier, or a direction held from before (after
                // landing, a skid, a teeter): walk, as in Melee.
                f.facing = facing_of(dir);
                if f.action != Action::Walk {
                    set_action(f, Action::Walk);
                }
                // Start (or turn) at a creep, then build up to full walking
                // speed: a keyboard gets slow steps from a tap and a brisk
                // walk from holding.
                if f.velocity.x * dir < c.walk_start_speed {
                    f.velocity.x = c.walk_start_speed * dir;
                }
                accelerate(f, c.walk_speed * dir, c.walk_accel, c);
            }
        }
    }
}

fn air(f: &mut Fighter, dir: i32, buttons: u32, pressed: u32, c: &CharacterDef) {
    if matches!(f.action, Action::Aerial { .. }) && attack::finished(f, c) {
        enter_fall(f, c);
    }
    if f.action == Action::AirDodge {
        defense::air_dodge(f, c);
        return;
    }
    if matches!(f.action, Action::Aerial { .. } | Action::Helpless)
        || (pressed & INPUT_ATTACK as u32 != 0 && attack::start(f, dir, buttons, c))
    {
        // Attacking: no jump, but gravity, drift and fast fall below go on,
        // and a running jump keeps its momentum until the attack ends.
        // Helpless: the same, until landing.
    } else if pressed & INPUT_SHIELD as u32 != 0 {
        defense::start_air_dodge(f, dir, buttons, c);
        return;
    } else if pressed & INPUT_JUMP as u32 != 0 && f.jumps_left > 0 {
        // Air jump: new upward speed, and the held direction *replaces* the
        // old horizontal momentum.
        f.velocity.y = c.double_jump_velocity;
        f.velocity.x = c.double_jump_speed * dir;
        f.jumps_left -= 1;
        f.fast_falling = false;
        set_action(f, Action::Jump);
    } else if f.action == Action::Jump && f.action_frame >= c.jump_frames {
        enter_fall(f, c);
    }

    // Fast fall, as in Melee: falling, with down flicked no more than
    // `fast_fall_flick_frames` ago and still held (a slow stick push
    // doesn't count; keys and the D-pad always flick).
    if !f.fast_falling && f.velocity.y < Fx::ZERO && f.down_flick_frames < c.fast_fall_flick_frames
    {
        f.fast_falling = true;
        f.down_flick_frames = USED_UP;
    }
    f.velocity.y = if f.fast_falling {
        -c.fast_fall_speed
    } else {
        (f.velocity.y - c.gravity).max(-c.max_fall_speed)
    };

    // Drift: steer toward air speed; above it (a running jump) or with no
    // input, air friction slows the fighter. Facing doesn't change.
    let v = f.velocity.x;
    // Launch speed left over from being hit wears off faster.
    let friction = if faster_than_moving(f, c) {
        c.launch_drag
    } else {
        c.air_friction
    };
    if dir == 0 {
        f.velocity.x = approach(v, Fx::ZERO, friction);
    } else {
        let target = c.air_speed * dir;
        if v.signum() == target.signum() && v.abs() > target.abs() {
            f.velocity.x = approach(v, target, friction);
        } else {
            f.velocity.x = approach(v, target, c.air_accel);
        }
    }
}

/// One frame of movement for `f`. `pressed` holds the buttons pressed this
/// frame (not held from the last one). Ends by moving the fighter by its
/// velocity; stage collision runs next.
pub fn apply(f: &mut Fighter, buttons: u32, pressed: u32, c: &CharacterDef) {
    f.action_frame = f.action_frame.saturating_add(1);
    track_down_flick(f, buttons, pressed);
    if f.action == Action::Hitstun {
        if f.hitstun > 0 {
            hitstun(f, c);
            f.position += f.velocity;
            return;
        }
        // Over: free to act on this very frame.
        let free = if f.grounded {
            Action::Idle
        } else {
            Action::Fall
        };
        set_action(f, free);
    }
    // Keep the action consistent with `grounded` (spawns, tests, respawns).
    if f.grounded && f.action.is_air() {
        set_action(f, Action::Idle);
    } else if !f.grounded && !f.action.is_air() {
        set_action(f, Action::Fall);
    }

    let both = (INPUT_LEFT | INPUT_RIGHT) as u32;
    f.both_frames = if buttons & both == both {
        f.both_frames.saturating_add(1)
    } else {
        0
    };
    let dir = resolve_dir(buttons, pressed, f.last_dir, f.both_frames);
    f.last_dir = dir as i8;
    if f.grounded {
        ground(f, dir, buttons, pressed, c);
    } else {
        air(f, dir, buttons, pressed, c);
    }

    f.position += f.velocity;
}
