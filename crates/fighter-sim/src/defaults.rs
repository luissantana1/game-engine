//! Character and stage definitions: read-only data, the same on every
//! peer and not part of rollback state. Phase F loads them from JSON; until
//! then the built-in defaults below are the only ones.
//!
//! Units: 1 = one metre (about a character's height). Speeds are per frame
//! at 60 frames per second, so 3 m/s is 0.05.

use crate::fx::{Fx, Vec2Fx};
use crate::math::Aabb;

/// How a character moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterDef {
    pub name: String,
    /// Ground speed, per frame.
    pub walk_speed: Fx,
    /// Top horizontal speed in the air, per frame.
    pub air_speed: Fx,
    /// Horizontal speed gained per frame in the air.
    pub air_accel: Fx,
    /// Upward speed of the ground jump, per frame.
    pub jump_velocity: Fx,
    /// Upward speed of each air jump, per frame.
    pub double_jump_velocity: Fx,
    /// Ground jump plus air jumps.
    pub max_jumps: u8,
    /// Downward speed gained per frame.
    pub gravity: Fx,
    /// Fastest fall, per frame.
    pub max_fall_speed: Fx,
    /// Body box for stage collision, relative to the feet, facing right.
    pub body: Aabb,
}

/// The arena.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageDef {
    pub name: String,
    /// The solid platform. Fighters stand on its top.
    pub platform: Aabb,
    /// Leaving this box loses a stock (Phase E). Until then the fighter
    /// respawns.
    pub blast_zone: Aabb,
    /// Where players 0..4 start and respawn (feet).
    pub spawns: [Vec2Fx; 4],
}

fn v(x: Fx, y: Fx) -> Vec2Fx {
    Vec2Fx::new(x, y)
}

fn r(n: i32, d: i32) -> Fx {
    Fx::from_ratio(n, d)
}

/// The built-in character: snappy N64-style movement.
pub fn default_character() -> CharacterDef {
    CharacterDef {
        name: "default".into(),
        walk_speed: r(1, 20),             // 3 m/s
        air_speed: r(9, 200),             // 2.7 m/s
        air_accel: r(1, 250),             // top air speed in ~11 frames
        jump_velocity: r(4, 25),          // 0.16: about 1.6 m high, apex at 20 frames
        double_jump_velocity: r(13, 100), // 0.13: about 1.05 m more
        max_jumps: 2,
        gravity: r(1, 125),       // 0.008 per frame²
        max_fall_speed: r(9, 50), // 0.18 = 10.8 m/s
        // 0.4 m wide, 1 m tall, standing on its feet.
        body: Aabb::new(v(Fx::ZERO, Fx::HALF), v(r(1, 5), Fx::HALF)),
    }
}

/// The built-in stage: one 8 m platform whose top is at y = 0.
pub fn default_stage() -> StageDef {
    StageDef {
        name: "default".into(),
        platform: Aabb::new(v(Fx::ZERO, -Fx::HALF), v(Fx::from_int(4), Fx::HALF)),
        // x -10..10, y -6..9.
        blast_zone: Aabb::new(v(Fx::ZERO, r(3, 2)), v(Fx::from_int(10), r(15, 2))),
        spawns: [
            v(Fx::from_int(-2), Fx::ZERO),
            v(Fx::from_int(2), Fx::ZERO),
            v(Fx::from_int(-3), Fx::ZERO),
            v(Fx::from_int(3), Fx::ZERO),
        ],
    }
}
