//! Stage collision: standing on the platform, landing, walking off, being
//! pushed out of its sides, and leaving the blast zone.

use crate::defaults::{CharacterDef, StageDef};
use crate::fx::{Fx, Vec2Fx};
use crate::math::Facing;
use crate::state::Fighter;

/// The fighter's body box in world space.
fn body(f: &Fighter, c: &CharacterDef) -> crate::math::Aabb {
    c.body.mirrored(f.facing).translated(f.position)
}

/// Resolve the fighter against the platform after it moved.
pub fn collide(f: &mut Fighter, c: &CharacterDef, s: &StageDef) {
    let top = s.platform.max().y;
    let b = body(f, c);
    let over_platform = b.min().x < s.platform.max().x && b.max().x > s.platform.min().x;

    if f.grounded {
        if over_platform {
            f.position.y = top;
            f.velocity.y = Fx::ZERO;
        } else {
            // Walked off the edge: the ground jump is gone, air jumps stay.
            f.grounded = false;
            f.jumps_left = f.jumps_left.min(c.max_jumps.saturating_sub(1));
        }
    } else {
        let prev_y = f.position.y - f.velocity.y;
        let falling = f.velocity.y <= Fx::ZERO;
        if falling && over_platform && prev_y >= top && f.position.y <= top {
            f.position.y = top;
            f.velocity.y = Fx::ZERO;
            f.grounded = true;
            f.jumps_left = c.max_jumps;
        }
    }

    // Inside the platform (came in from the side or below): push out of the
    // nearest side.
    let b = body(f, c);
    if b.overlaps(&s.platform) {
        let half = b.half.x;
        f.position.x = if f.position.x < s.platform.center.x {
            s.platform.min().x - half
        } else {
            s.platform.max().x + half
        };
        f.velocity.x = Fx::ZERO;
    }
}

/// Put the fighter at its spawn point, standing, facing the stage centre.
pub fn respawn(f: &mut Fighter, c: &CharacterDef, s: &StageDef) {
    let spawn = s.spawns[f.player as usize % s.spawns.len()];
    f.position = spawn;
    f.velocity = Vec2Fx::ZERO;
    f.grounded = true;
    f.jumps_left = c.max_jumps;
    f.facing = if spawn.x > s.platform.center.x {
        Facing::Left
    } else {
        Facing::Right
    };
}

/// Outside the blast zone: respawn. (Phase E turns this into losing a
/// stock.)
pub fn check_blast_zone(f: &mut Fighter, c: &CharacterDef, s: &StageDef) {
    let (lo, hi) = (s.blast_zone.min(), s.blast_zone.max());
    let p = f.position;
    if p.x < lo.x || p.x > hi.x || p.y < lo.y || p.y > hi.y {
        respawn(f, c, s);
    }
}
