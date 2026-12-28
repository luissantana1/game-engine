//! Stage collision with the Melee-style ECB (spec 007, D11): landing with
//! the bottom point, walls with the side points, ceilings with the top
//! point, edges, dropping through platforms, and the blast zone.

use rollback_net::input::{INPUT_ATTACK, INPUT_DOWN, INPUT_JUMP, INPUT_SHIELD};

use crate::action::Action;
use crate::attack;
use crate::defaults::{CharacterDef, Platform, PlatformKind, StageDef};
use crate::fx::{Fx, Vec2Fx};
use crate::math::Facing;
use crate::movement;
use crate::state::Fighter;

/// Leave the ground: the ground jump is spent, air jumps stay, and the ECB
/// bottom point stays frozen at the feet for `airborne_lock_frames`.
fn become_airborne(f: &mut Fighter, c: &CharacterDef) {
    f.grounded = false;
    f.fast_falling = false;
    // Sliding off an edge while hit doesn't end the hitstun.
    if f.action != Action::Hitstun {
        movement::enter_fall(f, c);
    }
    f.jumps_left = f.jumps_left.min(c.max_jumps.saturating_sub(1));
    f.ecb_lock = c.airborne_lock_frames;
}

fn land(f: &mut Fighter, index: usize, platform: &Platform, c: &CharacterDef) {
    f.position.y = platform.top();
    f.velocity.y = Fx::ZERO;
    f.grounded = true;
    f.ground = index as u8;
    f.jumps_left = c.max_jumps;
    f.ecb = c.ecb_ground;
    f.ecb_lock = 0;
    f.skip_platform = 0;
    f.ledge_used = false;
    f.fast_falling = false;
    if f.action == Action::Hitstun {
        return; // slides on until the hitstun ends
    }
    f.landing_lag = match (f.action, attack::current(f, c)) {
        (Action::Aerial { .. }, Some(m)) => m.landing_lag,
        (Action::AirDodge | Action::Helpless, _) => c.dodge.landing_lag,
        _ => c.landing_lag_frames,
    };
    if f.action == Action::AirDodge && f.invulnerable <= c.dodge.air.safe_frames {
        f.invulnerable = 0; // landing ends the dodge's protection
    }
    f.queued_presses = 0;
    movement::set_action(f, Action::Landing);
}

/// Down pressed (without jump, attack or shield) while standing on a pass-through platform:
/// fall through it, as in Melee. Airborne with a small downward speed,
/// horizontal speed clamped to air speed, and that platform ignored by
/// landing until the fighter is below it. Runs before movement; returns
/// whether it dropped (so the same down press isn't also a fast fall).
pub fn drop_through(f: &mut Fighter, pressed: u32, c: &CharacterDef, s: &StageDef) -> bool {
    let down = pressed & INPUT_DOWN as u32 != 0;
    let other = pressed & (INPUT_JUMP | INPUT_ATTACK | INPUT_SHIELD) as u32 != 0;
    let on_pass_through = f.grounded
        && f.action.actionable_on_ground()
        && s.platforms
            .get(f.ground as usize)
            .is_some_and(|p| p.kind == PlatformKind::PassThrough);
    if down && !other && on_pass_through {
        become_airborne(f, c);
        f.skip_platform = f.ground + 1;
        // The drop's down press can't also be a fast fall.
        f.down_flick_frames = movement::USED_UP;
        f.velocity.y = -c.drop_speed;
        return true;
    }
    false
}

/// Resolve the fighter against the stage after it moved.
/// `prev_position` / `prev_ecb` are where its ECB was last frame, for the
/// swept floor and ceiling tests.
pub fn collide(
    f: &mut Fighter,
    prev_position: Vec2Fx,
    prev_ecb: crate::Ecb,
    c: &CharacterDef,
    s: &StageDef,
) {
    // At an edge: the bottom point (the position) is no longer over the
    // platform. Standing and walking stop there and teeter, as in Melee;
    // dashing, running, skids, jumpsquat and landing slides go off.
    if f.grounded {
        match s.platforms.get(f.ground as usize) {
            Some(p) if p.spans(f.position.x) => {
                f.position.y = p.top();
                f.velocity.y = Fx::ZERO;
            }
            Some(p) if f.action.stays_on() => {
                f.position.x = f.position.x.max(p.rect.min().x).min(p.rect.max().x);
                f.position.y = p.top();
                f.velocity = Vec2Fx::ZERO;
            }
            Some(p) if f.action.teeters() => {
                f.position.x = f.position.x.max(p.rect.min().x).min(p.rect.max().x);
                f.position.y = p.top();
                f.velocity = Vec2Fx::ZERO;
                if f.action != Action::Teeter {
                    movement::set_action(f, Action::Teeter);
                }
            }
            _ => become_airborne(f, c),
        }
    }

    // This frame's ECB: the state's shape, except that a locked bottom
    // point keeps last frame's height (Melee freezes only the bottom).
    let mut ecb = if f.grounded { c.ecb_ground } else { c.ecb_air };
    if f.ecb_lock > 0 {
        f.ecb_lock -= 1;
        ecb.bottom = f.ecb.bottom;
    }
    f.ecb = ecb;

    // A dropped-through platform counts again once the bottom point is
    // below it.
    if let Some(p) = (f.skip_platform as usize)
        .checked_sub(1)
        .and_then(|i| s.platforms.get(i))
        && f.ecb.bottom_point(f.position).y < p.rect.min().y
    {
        f.skip_platform = 0;
    }

    if !f.grounded && f.velocity.y <= Fx::ZERO {
        // Landing: the bottom point crossed a platform top this frame. The
        // highest such platform wins (index breaks ties).
        let was = prev_ecb.bottom_point(prev_position).y;
        let now = f.ecb.bottom_point(f.position).y;
        let skip = f.skip_platform as usize;
        let hit = s
            .platforms
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                i + 1 != skip && was >= p.top() && now <= p.top() && p.spans(f.position.x)
            })
            .max_by(|(ia, a), (ib, b)| a.top().cmp(&b.top()).then(ib.cmp(ia)));
        if let Some((i, p)) = hit {
            land(f, i, p, c);
        }
    } else if !f.grounded {
        // Ceilings: the top point crossed a solid platform's underside.
        let was = prev_ecb.top_point(prev_position).y;
        let now = f.ecb.top_point(f.position).y;
        for p in s.platforms.iter().filter(|p| p.kind == PlatformKind::Solid) {
            let under = p.rect.min().y;
            let inside_x = f.position.x > p.rect.min().x && f.position.x < p.rect.max().x;
            if was <= under && now > under && inside_x {
                f.position.y = under - f.ecb.top;
                f.velocity.y = Fx::ZERO;
            }
        }
    }

    // Walls: a side point inside a solid platform pushes the fighter out so
    // that point sits on the wall.
    for p in s.platforms.iter().filter(|p| p.kind == PlatformKind::Solid) {
        let inside = |pt: Vec2Fx| {
            let (lo, hi) = (p.rect.min(), p.rect.max());
            pt.x > lo.x && pt.x < hi.x && pt.y > lo.y && pt.y < hi.y
        };
        let left_in = inside(f.ecb.left_point(f.position));
        let right_in = inside(f.ecb.right_point(f.position));
        let push_right = match (left_in, right_in) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            (true, true) => Some(f.position.x >= p.rect.center.x),
            (false, false) => None,
        };
        if let Some(right) = push_right {
            f.position.x = if right {
                p.rect.max().x + f.ecb.half_width
            } else {
                p.rect.min().x - f.ecb.half_width
            };
            f.velocity.x = Fx::ZERO;
        }
    }
}

/// Put the fighter at its spawn point, standing on the platform under it,
/// facing the stage centre.
pub fn respawn(f: &mut Fighter, c: &CharacterDef, s: &StageDef) {
    let spawn = s.spawns[f.player as usize % s.spawns.len()];
    f.position = spawn;
    f.velocity = Vec2Fx::ZERO;
    f.damage = Fx::ZERO;
    f.shield = c.shield.max;
    f.shield_stun = 0;
    f.partner = 0;
    f.hitlag = 0;
    f.hitstun = 0;
    f.jumps_left = c.max_jumps;
    f.ecb_lock = 0;
    f.skip_platform = 0;
    f.ledge_used = false;
    f.ledge_cooldown = 0;
    f.fast_falling = false;
    match s
        .platforms
        .iter()
        .position(|p| p.top() == spawn.y && p.spans(spawn.x))
    {
        Some(i) => {
            f.grounded = true;
            movement::set_action(f, Action::Idle);
            f.ground = i as u8;
            f.ecb = c.ecb_ground;
        }
        None => {
            f.grounded = false;
            movement::set_action(f, Action::Fall);
            f.ecb = c.ecb_air;
        }
    }
    f.facing = if spawn.x > s.blast_zone.center.x {
        Facing::Left
    } else {
        Facing::Right
    };
}

/// Whether the fighter has left the arena (by its position, not the ECB).
pub fn outside_blast_zone(f: &Fighter, s: &StageDef) -> bool {
    let (lo, hi) = (s.blast_zone.min(), s.blast_zone.max());
    let p = f.position;
    p.x < lo.x || p.x > hi.x || p.y < lo.y || p.y > hi.y
}
