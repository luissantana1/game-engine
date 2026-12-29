//! Character and stage definitions: read-only data, the same on every
//! peer and not part of rollback state. The game loads them from JSON
//! ([`crate::data`]); the built-in ones below stand in for a missing or
//! broken file, and are what the tests use.
//!
//! Units: 1 = one metre (about a character's height). Speeds are per frame
//! at 60 frames per second, so 3 m/s is 0.05.

use serde::{Deserialize, Serialize};

use crate::attack::{HitboxDef, MoveDef, MoveInput};
use crate::defense::{DodgeDef, ShieldDef};
use crate::ecb::Ecb;
use crate::fx::{Fx, Vec2Fx};
use crate::grab::GrabDef;
use crate::ledge::{GetUp, LedgeDef};
use crate::math::Aabb;
use crate::state::Fighter;

/// How a character moves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
    /// Horizontal speed lost per frame while launched, and afterwards
    /// while still faster than a run or jump.
    pub launch_drag: Fx,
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
    /// Divides the part of a launch that grows with damage: heavier than 1
    /// flies less far.
    pub weight: Fx,
    /// Where the fighter can be hit, relative to its position, facing
    /// right.
    pub hurtbox: Aabb,
    pub shield: ShieldDef,
    pub dodge: DodgeDef,
    pub grab: GrabDef,
    pub ledge: LedgeDef,
    /// Attacks; `Action::Attack` and `Action::Aerial` index into this.
    pub moves: Vec<MoveDef>,
}

/// `f`'s character. `cast` is one per player, in player order; with fewer
/// characters than players they repeat.
pub fn of<'a>(cast: &'a [CharacterDef], f: &Fighter) -> &'a CharacterDef {
    &cast[f.player as usize % cast.len()]
}

/// What collides with a platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlatformKind {
    /// Floor, walls and ceiling.
    Solid,
    /// Only the top, and only from above: jump up through it, drop down
    /// through it with down.
    PassThrough,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageDef {
    pub name: String,
    /// Everything fighters stand on. Index 0 is the main stage.
    pub platforms: Vec<Platform>,
    /// Leaving this box loses a stock.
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
        launch_drag: r(1, 500),   // 0.002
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
        weight: Fx::ONE,
        // The body without the hat brim and the arms.
        hurtbox: Aabb::new(v(Fx::ZERO, Fx::HALF), v(r(9, 50), Fx::HALF)),
        shield: ShieldDef::default(),
        dodge: DodgeDef::default(),
        grab: GrabDef::default(),
        ledge: LedgeDef {
            grab_out: r(9, 20),
            grab_down_min: r(1, 4),
            grab_down_max: r(23, 20),
            hang_out: r(11, 50),
            hang_down: r(4, 5),
            catch_frames: 7,
            invulnerable_frames: 36,
            max_hang_frames: 300, // 5 s
            cooldown_frames: 30,
            climb: GetUp {
                frames: 32,
                rise_frames: 16,
                move_frames: 32,
                invulnerable_frames: 28,
                distance: r(3, 10),
            },
            // Ends 1.6 m in; open for its last 10 frames.
            roll: GetUp {
                frames: 46,
                rise_frames: 16,
                move_frames: 36,
                invulnerable_frames: 36,
                distance: r(8, 5),
            },
            // Safe until the sweep comes out.
            attack: GetUp {
                frames: 46,
                rise_frames: 16,
                move_frames: 22,
                invulnerable_frames: 23,
                distance: r(3, 10),
            },
            jump_velocity: r(9, 50), // 0.18: ~1.9 m, 1 m above the floor
            jump_speed: r(1, 50),
        },
        // Hitboxes were measured from the clips: the fist, the blade or
        // rod, and the foot during the active frames, a little generous.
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
                hitboxes: vec![HitboxDef {
                    first: 0,
                    last: 2,
                    aabb: Aabb::new(v(r(28, 100), r(58, 100)), v(r(18, 100), r(10, 100))),
                    damage: Fx::from_int(3),
                    base_knockback: r(55, 1000),
                    knockback_scaling: r(3, 10_000),
                    angle_deg: 70,
                }],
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
                hitboxes: vec![HitboxDef {
                    first: 0,
                    last: 3,
                    aabb: Aabb::new(v(r(37, 100), r(42, 100)), v(r(27, 100), r(36, 100))),
                    damage: Fx::from_int(12),
                    base_knockback: r(70, 1000),
                    knockback_scaling: r(19, 10_000),
                    angle_deg: 40,
                }],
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
                hitboxes: vec![
                    // The leg rising in front, then over and behind.
                    HitboxDef {
                        first: 0,
                        last: 1,
                        aabb: Aabb::new(v(r(12, 100), r(84, 100)), v(r(18, 100), r(24, 100))),
                        damage: Fx::from_int(8),
                        base_knockback: r(75, 1000),
                        knockback_scaling: r(17, 10_000),
                        angle_deg: 80,
                    },
                    HitboxDef {
                        first: 2,
                        last: 3,
                        aabb: Aabb::new(v(r(-8, 100), r(90, 100)), v(r(20, 100), r(20, 100))),
                        damage: Fx::from_int(8),
                        base_knockback: r(75, 1000),
                        knockback_scaling: r(17, 10_000),
                        angle_deg: 80,
                    },
                ],
            },
            // Low sweep: 24 frames (0.4 s). Pops the target up for an aerial.
            MoveDef {
                name: "down_attack".into(),
                input: MoveInput::Down,
                aerial: false,
                startup: 6,
                active: 4,
                recovery: 14,
                landing_lag: 0,
                hitboxes: vec![HitboxDef {
                    first: 0,
                    last: 3,
                    aabb: Aabb::new(v(r(26, 100), r(11, 100)), v(r(20, 100), r(11, 100))),
                    damage: Fx::from_int(7),
                    base_knockback: r(75, 1000),
                    knockback_scaling: r(10, 10_000),
                    angle_deg: 78,
                }],
            },
            // Split kick: 26 frames (0.43 s). Out for long and on both
            // sides, launching each target away; weak after 3 frames.
            MoveDef {
                name: "neutral_air".into(),
                input: MoveInput::Neutral,
                aerial: true,
                startup: 4,
                active: 10,
                recovery: 12,
                landing_lag: 6,
                hitboxes: vec![
                    kick(0, 2, r(29, 100), r(44, 100), 8, 45),
                    kick(0, 2, r(-27, 100), r(33, 100), 8, 135),
                    kick(3, 9, r(29, 100), r(44, 100), 5, 45),
                    kick(3, 9, r(-27, 100), r(33, 100), 5, 135),
                ],
            },
            // Overhead tool swing: 30 frames (0.5 s). The hardest aerial;
            // from a short hop it lands in its landing lag.
            MoveDef {
                name: "forward_air".into(),
                input: MoveInput::Forward,
                aerial: true,
                startup: 8,
                active: 4,
                recovery: 18,
                landing_lag: 12,
                hitboxes: vec![
                    // Overhead, then down in front.
                    HitboxDef {
                        first: 0,
                        last: 0,
                        aabb: Aabb::new(v(r(32, 100), r(94, 100)), v(r(14, 100), r(24, 100))),
                        damage: Fx::from_int(11),
                        base_knockback: r(70, 1000),
                        knockback_scaling: r(18, 10_000),
                        angle_deg: 42,
                    },
                    HitboxDef {
                        first: 1,
                        last: 3,
                        aabb: Aabb::new(v(r(50, 100), r(47, 100)), v(r(29, 100), r(23, 100))),
                        damage: Fx::from_int(11),
                        base_knockback: r(70, 1000),
                        knockback_scaling: r(18, 10_000),
                        angle_deg: 42,
                    },
                ],
            },
            // Overhead arc: 26 frames (0.43 s). Reaches over the head, from
            // in front to behind; sends straight up.
            MoveDef {
                name: "up_attack".into(),
                input: MoveInput::Up,
                aerial: false,
                startup: 5,
                active: 5,
                recovery: 16,
                landing_lag: 0,
                hitboxes: vec![
                    HitboxDef {
                        first: 0,
                        last: 1,
                        aabb: Aabb::new(v(r(17, 100), r(92, 100)), v(r(24, 100), r(28, 100))),
                        damage: Fx::from_int(8),
                        base_knockback: r(80, 1000),
                        knockback_scaling: r(14, 10_000),
                        angle_deg: 86,
                    },
                    HitboxDef {
                        first: 2,
                        last: 4,
                        aabb: Aabb::new(v(r(-28, 100), r(88, 100)), v(r(32, 100), r(24, 100))),
                        damage: Fx::from_int(8),
                        base_knockback: r(80, 1000),
                        knockback_scaling: r(14, 10_000),
                        angle_deg: 94,
                    },
                ],
            },
            // Mule kick: 28 frames (0.47 s). The strongest aerial, but only
            // behind.
            MoveDef {
                name: "back_air".into(),
                input: MoveInput::Back,
                aerial: true,
                startup: 7,
                active: 4,
                recovery: 17,
                landing_lag: 10,
                hitboxes: vec![HitboxDef {
                    first: 0,
                    last: 3,
                    aabb: Aabb::new(v(r(-31, 100), r(49, 100)), v(r(19, 100), r(13, 100))),
                    damage: Fx::from_int(12),
                    base_knockback: r(75, 1000),
                    knockback_scaling: r(20, 10_000),
                    angle_deg: 142,
                }],
            },
            // Double stomp: 32 frames (0.53 s). Drives a target in the air
            // straight down; one on the floor bounces.
            MoveDef {
                name: "down_air".into(),
                input: MoveInput::Down,
                aerial: true,
                startup: 9,
                active: 5,
                recovery: 18,
                landing_lag: 14,
                hitboxes: vec![HitboxDef {
                    first: 0,
                    last: 4,
                    aabb: Aabb::new(v(r(3, 100), r(6, 100)), v(r(17, 100), r(15, 100))),
                    damage: Fx::from_int(10),
                    base_knockback: r(60, 1000),
                    knockback_scaling: r(14, 10_000),
                    angle_deg: 270,
                }],
            },
            // The low sweep, out of a ledge hang: clears the space in front.
            MoveDef {
                name: "ledge_attack".into(),
                input: MoveInput::Ledge,
                aerial: false,
                startup: 22,
                active: 4,
                recovery: 20,
                landing_lag: 0,
                hitboxes: vec![HitboxDef {
                    first: 0,
                    last: 3,
                    aabb: Aabb::new(v(r(26, 100), r(14, 100)), v(r(22, 100), r(14, 100))),
                    damage: Fx::from_int(8),
                    base_knockback: r(85, 1000),
                    knockback_scaling: r(9, 10_000),
                    angle_deg: 45,
                }],
            },
        ],
    }
}

/// One foot of the split kick, out for frames `first..=last`.
fn kick(first: u16, last: u16, x: Fx, y: Fx, damage: i32, angle_deg: u16) -> HitboxDef {
    HitboxDef {
        first,
        last,
        aabb: Aabb::new(v(x, y), v(r(17, 100), r(13, 100))),
        damage: Fx::from_int(damage),
        base_knockback: r(8 * damage, 1000),
        knockback_scaling: r(12, 10_000),
        angle_deg,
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
