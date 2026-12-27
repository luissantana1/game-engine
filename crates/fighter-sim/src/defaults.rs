//! Character and stage definitions: read-only data, the same on every
//! peer and not part of rollback state. Phase F loads them from JSON; until
//! then the built-in defaults below are the only ones.
//!
//! Units: 1 = one metre (about a character's height). Speeds are per frame
//! at 60 frames per second, so 3 m/s is 0.05.

use crate::attack::{MoveDef, MoveInput};
use crate::ecb::Ecb;
use crate::fx::{Fx, Vec2Fx};
use crate::math::Aabb;

/// How a character moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterDef {
    pub name: String,
    /// Top walking speed (walk modifier held), per frame.
    pub walk_speed: Fx,
    /// Speed a walk starts at (a slow creep), per frame.
    pub walk_start_speed: Fx,
    /// Walking speed gained per frame, from the creep up to `walk_speed`:
    /// a tap takes small slow steps, holding builds to a brisk walk.
    pub walk_accel: Fx,
    /// Speed set at once when a dash starts, per frame.
    pub dash_speed: Fx,
    /// Frames a dash lasts before it becomes a run.
    pub dash_frames: u16,
    /// Frames at the start of a dash in which reversing dashes the other
    /// way (dash dance). Equal to `dash_frames`: any time in the dash.
    pub dash_reverse_frames: u16,
    /// Top running speed, per frame.
    pub run_speed: Fx,
    /// Dash and run speed gained per frame.
    pub run_accel: Fx,
    /// Ground friction: speed lost per frame when not accelerating.
    pub traction: Fx,
    /// Shortest skid after letting go of a run.
    pub run_brake_frames: u16,
    /// Frames a turn-around from a run takes.
    pub run_turn_frames: u16,
    /// Frames on the ground before a jump leaves it.
    pub jumpsquat_frames: u16,
    /// Frames of landing lag after a normal landing.
    pub landing_lag_frames: u16,
    /// Top horizontal speed in the air, per frame.
    pub air_speed: Fx,
    /// Horizontal speed gained per frame in the air.
    pub air_accel: Fx,
    /// Horizontal speed lost per frame in the air with no input or above
    /// air speed.
    pub air_friction: Fx,
    /// Upward speed of the full ground jump, per frame.
    pub jump_velocity: Fx,
    /// Upward speed of a short hop (jump released during the jumpsquat).
    pub hop_velocity: Fx,
    /// Share of ground speed a jump carries into the air.
    pub jump_carry: Fx,
    /// Horizontal speed a jump adds in the held direction.
    pub jump_boost: Fx,
    /// Fastest horizontal speed when leaving the ground.
    pub jump_max_speed: Fx,
    /// Frames the jump state lasts (Melee: the jump animation). Ending it
    /// clamps horizontal speed to air speed, so momentum from the ground
    /// lasts about as long as a full jump's flight.
    pub jump_frames: u16,
    /// Upward speed of each air jump, per frame.
    pub double_jump_velocity: Fx,
    /// Horizontal speed of an air jump in the held direction (it replaces
    /// the old momentum).
    pub double_jump_speed: Fx,
    /// Ground jump plus air jumps.
    pub max_jumps: u8,
    /// Downward speed gained per frame.
    pub gravity: Fx,
    /// Fastest normal fall, per frame.
    pub max_fall_speed: Fx,
    /// Fall speed of a fast fall, per frame.
    pub fast_fall_speed: Fx,
    /// Frames a held down flick still starts a fast fall, counting the
    /// flick's own frame (Melee checks how long the stick has been down,
    /// so a flick just before the top of a jump still works).
    pub fast_fall_flick_frames: u8,
    /// Stage-collision diamond while standing; its bottom must be 0 (the
    /// bottom point is locked to the position on the ground).
    pub ecb_ground: Ecb,
    /// Stage-collision diamond in the air (until actions give their own,
    /// Phase C).
    pub ecb_air: Ecb,
    /// Frames the ECB bottom point stays frozen at the feet after leaving
    /// the ground (jump, walking off, dropping through). Melee uses 10.
    pub airborne_lock_frames: u8,
    /// Downward speed given by dropping through a platform, per frame.
    pub drop_speed: Fx,
    /// Attacks; `Action::Attack` and `Action::Aerial` index into this.
    pub moves: Vec<MoveDef>,
}

/// What collides with a platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformKind {
    /// Floor, walls and ceiling.
    Solid,
    /// Only the top, and only from above: jump up through it, drop down
    /// through it with down.
    PassThrough,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Platform {
    pub rect: Aabb,
    pub kind: PlatformKind,
}

impl Platform {
    /// Height fighters stand at.
    pub fn top(&self) -> Fx {
        self.rect.max().y
    }

    /// Whether `x` is over the platform (edges included).
    pub fn spans(&self, x: Fx) -> bool {
        x >= self.rect.min().x && x <= self.rect.max().x
    }
}

/// The arena.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageDef {
    pub name: String,
    /// Everything fighters stand on. Index 0 is the main stage.
    pub platforms: Vec<Platform>,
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
        // Our own values, tuned so the ratios between them are close to
        // Melee's (spec 007, "Melee reference").
        walk_speed: r(7, 200), // 2.1 m/s: half the run (Melee walks at ~0.7)
        walk_start_speed: r(1, 100), // 0.6 m/s: a creep
        walk_accel: r(1, 1200), // creep to full walk in 30 frames (0.5 s)
        dash_speed: r(3, 50),  // 3.6 m/s at once
        dash_frames: 16,       // 0.27 s: room for a human-paced dash dance
        dash_reverse_frames: 16, // the whole dash
        run_speed: r(7, 100),  // 4.2 m/s
        run_accel: r(1, 200),  // dash speed to run speed in 2 frames
        traction: r(3, 1000),  // a full-speed skid stops in ~23 frames
        run_brake_frames: 10,
        run_turn_frames: 14,
        jumpsquat_frames: 4,
        landing_lag_frames: 4,
        // Air speed and friction are set so the ground speed a jump
        // carries lasts the whole flight: a running jump starts ~1.6x air
        // speed, a standing one ~0.6x (Melee's spread is similar).
        air_speed: r(1, 25),      // 0.04 = 2.4 m/s
        air_accel: r(3, 1000),    // top air speed in ~13 frames
        air_friction: r(3, 5000), // 0.0006: a running jump's extra lasts ~40 frames
        jump_velocity: r(4, 25),  // 0.16: about 1.6 m high, apex at 20 frames
        hop_velocity: r(13, 125), // 0.104: about 0.68 m
        jump_carry: Fx::ONE,
        jump_boost: r(1, 40),       // 0.025
        jump_max_speed: r(13, 200), // 0.065
        jump_frames: 38,
        double_jump_velocity: r(3, 20), // 0.15: about 1.4 m more
        double_jump_speed: r(1, 25),    // 0.04
        max_jumps: 2,
        gravity: r(1, 125),          // 0.008 per frame²
        max_fall_speed: r(3, 25),    // 0.12 = 7.2 m/s, ~0.75 × jump speed
        fast_fall_speed: r(17, 100), // 0.17 = 10.2 m/s
        fast_fall_flick_frames: 4,
        // 0.4 m wide, 1 m tall. In the air the bottom point rides 0.12 m
        // above the feet, as in Melee, where it follows the legs.
        ecb_ground: Ecb {
            bottom: Fx::ZERO,
            side_y: Fx::HALF,
            half_width: r(1, 5),
            top: Fx::ONE,
        },
        ecb_air: Ecb {
            bottom: r(3, 25),
            side_y: r(11, 20),
            half_width: r(1, 5),
            top: Fx::ONE,
        },
        airborne_lock_frames: 10,
        drop_speed: r(1, 50), // 0.02 per frame
        moves: vec![
            // Quick poke: 16 frames (0.27 s).
            MoveDef {
                name: "jab".into(),
                input: MoveInput::Neutral,
                aerial: false,
                startup: 3,
                active: 3,
                recovery: 10,
                landing_lag: 0,
            },
            // Big swing: 32 frames (0.53 s), slides when used from a run.
            MoveDef {
                name: "forward_attack".into(),
                input: MoveInput::Forward,
                aerial: false,
                startup: 10,
                active: 4,
                recovery: 18,
                landing_lag: 0,
            },
            // Overhead swing: 24 frames (0.4 s), just fits a short hop.
            MoveDef {
                name: "up_air".into(),
                input: MoveInput::Up,
                aerial: true,
                startup: 5,
                active: 4,
                recovery: 15,
                landing_lag: 8,
            },
        ],
    }
}

/// The built-in stage: an 8 m solid platform whose top is at y = 0, with
/// two pass-through platforms at 1.4 m (a full jump lands on them) and one
/// at 2.7 m in the middle (a jump plus a double jump from the side ones).
pub fn default_stage() -> StageDef {
    let pass = |x: Fx, top: Fx| Platform {
        rect: Aabb::new(v(x, top - r(1, 20)), v(r(11, 10), r(1, 20))),
        kind: PlatformKind::PassThrough,
    };
    StageDef {
        name: "default".into(),
        platforms: vec![
            Platform {
                rect: Aabb::new(v(Fx::ZERO, -Fx::HALF), v(Fx::from_int(4), Fx::HALF)),
                kind: PlatformKind::Solid,
            },
            pass(r(-11, 5), r(7, 5)),
            pass(r(11, 5), r(7, 5)),
            pass(Fx::ZERO, r(27, 10)),
        ],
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
