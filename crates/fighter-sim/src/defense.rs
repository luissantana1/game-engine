//! Shielding and dodging, after Melee's rules (our own numbers).
//!
//! - **Shield**: hold it on the ground. Hits on the bubble do no damage but
//!   wear it down, stun the holder briefly and push them back. It also
//!   shrinks while held and regrows when not. Small, it leaves the head and
//!   feet open; used up, it breaks and leaves the fighter dizzy.
//! - **Out of a shield**: jump at once, attack to grab ([`crate::grab`]), press down to dodge on the spot, a
//!   side to roll that way, or let go (which takes a few frames).
//! - **Air dodge**: shield in the air. A burst in the held direction,
//!   untouchable for most of it, then helpless until landing. Landing
//!   keeps the sideways speed, so dodging into the floor slides.

use rollback_net::input::{
    INPUT_ATTACK, INPUT_DOWN, INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT, INPUT_SHIELD, INPUT_UP,
};

use serde::{Deserialize, Serialize};

use crate::action::Action;
use crate::defaults::CharacterDef;
use crate::fx::{Fx, Vec2Fx};
use crate::grab;
use crate::math::{Aabb, Facing, sin_deg};
use crate::movement::{self, set_action};
use crate::state::Fighter;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShieldDef {
    /// Strength of a whole shield, in percent of damage it can take.
    pub max: Fx,
    /// Strength lost per frame held.
    pub drain: Fx,
    /// Strength regained per frame not held.
    pub regen: Fx,
    /// The bubble's radius when whole and when used up.
    pub radius_full: Fx,
    pub radius_empty: Fx,
    /// Its centre above the feet.
    pub center_y: Fx,
    /// Shortest time it stays up.
    pub min_frames: u16,
    /// Frames from letting go until free to act.
    pub drop_frames: u16,
    /// A blocked hit stuns for `stun_base + damage / stun_divisor` frames.
    pub stun_base: u16,
    pub stun_divisor: i32,
    /// and pushes back at `push_base + damage * push_scaling` per frame.
    pub push_base: Fx,
    pub push_scaling: Fx,
    /// Frames of dizziness when it breaks.
    pub dizzy_frames: u16,
    /// Strength it comes back with after breaking.
    pub after_break: Fx,
}

/// A dodge: can't be hit from frame `safe_from` for `safe_frames`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DodgeTiming {
    pub frames: u16,
    pub safe_from: u16,
    pub safe_frames: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DodgeDef {
    pub spot: DodgeTiming,
    pub roll: DodgeTiming,
    /// Frames of the roll that move, from `safe_from` on.
    pub roll_move_frames: u16,
    pub roll_speed: Fx,
    pub air: DodgeTiming,
    /// Speed of the air dodge's burst, and the share kept each frame.
    pub air_speed: Fx,
    pub air_decay: Fx,
    /// Frames before gravity acts again.
    pub air_float_frames: u16,
    /// Landing lag out of an air dodge or helpless fall.
    pub landing_lag: u16,
}

impl Default for ShieldDef {
    fn default() -> Self {
        let r = Fx::from_ratio;
        ShieldDef {
            max: Fx::from_int(50),
            drain: r(1, 6), // 5 s held
            regen: r(1, 12),
            radius_full: r(62, 100),
            radius_empty: r(12, 100),
            center_y: Fx::HALF,
            min_frames: 6,
            drop_frames: 8,
            stun_base: 2,
            stun_divisor: 2,
            push_base: r(2, 100),
            push_scaling: r(3, 1000),
            dizzy_frames: 180, // 3 s
            after_break: Fx::from_int(25),
        }
    }
}

impl Default for DodgeDef {
    fn default() -> Self {
        let r = Fx::from_ratio;
        DodgeDef {
            spot: DodgeTiming {
                frames: 24,
                safe_from: 2,
                safe_frames: 14,
            },
            roll: DodgeTiming {
                frames: 30,
                safe_from: 4,
                safe_frames: 16,
            },
            roll_move_frames: 18,
            roll_speed: r(9, 100), // 1.6 m
            air: DodgeTiming {
                frames: 44,
                safe_from: 4,
                safe_frames: 25,
            },
            air_speed: r(18, 100), // ~1.7 m in all
            air_decay: r(9, 10),
            air_float_frames: 28,
            landing_lag: 10,
        }
    }
}

/// The shield's bubble: centre and radius. `None` when it isn't up.
pub fn bubble(f: &Fighter, c: &CharacterDef) -> Option<(Vec2Fx, Fx)> {
    let s = &c.shield;
    (f.action == Action::Shield).then(|| {
        let left = f.shield.max(Fx::ZERO) / s.max;
        let radius = s.radius_empty + (s.radius_full - s.radius_empty) * left;
        let center = Vec2Fx::new(f.position.x, f.position.y + s.center_y);
        (center, radius)
    })
}

/// Whether a hit area touches the bubble.
pub fn blocks((center, radius): (Vec2Fx, Fx), area: &Aabb) -> bool {
    let (lo, hi) = (area.min(), area.max());
    let dx = center.x - center.x.max(lo.x).min(hi.x);
    let dy = center.y - center.y.max(lo.y).min(hi.y);
    dx * dx + dy * dy <= radius * radius
}

/// A blocked hit: wears the shield down, stuns and pushes away from the
/// attacker (`push_dir`: −1 or 1).
pub fn block(f: &mut Fighter, damage: Fx, push_dir: i32, c: &CharacterDef) {
    let s = &c.shield;
    f.shield -= damage;
    f.shield_stun = s.stun_base + (damage / s.stun_divisor).to_int().max(0) as u16;
    f.velocity.x = (s.push_base + damage * s.push_scaling) * push_dir;
    if f.shield <= Fx::ZERO {
        break_shield(f, c);
    }
}

fn break_shield(f: &mut Fighter, c: &CharacterDef) {
    f.shield = c.shield.after_break;
    f.shield_stun = 0;
    set_action(f, Action::Dizzy);
}

/// Shields regrow while not in use.
pub fn regrow(f: &mut Fighter, c: &CharacterDef) {
    if !matches!(f.action, Action::Shield | Action::Dizzy) {
        f.shield = (f.shield + c.shield.regen).min(c.shield.max);
    }
}

/// Make the fighter untouchable once its dodge gets that far.
fn protect(f: &mut Fighter, t: DodgeTiming) {
    if f.action_frame == t.safe_from {
        f.invulnerable = f.invulnerable.max(t.safe_frames);
    }
}

/// What a frame of ground defence leads to.
pub enum Next {
    /// Still busy: slide by friction and do nothing else.
    Busy,
    /// Free to act on this very frame.
    Free,
    /// Not defending.
    Other,
}

/// One frame of shielding, dodging or dizziness on the ground.
pub fn ground(f: &mut Fighter, buttons: u32, pressed: u32, c: &CharacterDef) -> Next {
    let d = &c.dodge;
    let over = match f.action {
        Action::Shield => {
            shield(f, buttons, pressed, c);
            false
        }
        Action::ShieldDrop => f.action_frame >= c.shield.drop_frames,
        Action::Dizzy => f.action_frame >= c.shield.dizzy_frames,
        Action::SpotDodge => {
            protect(f, d.spot);
            f.action_frame >= d.spot.frames
        }
        Action::Roll => {
            protect(f, d.roll);
            let n = f.action_frame;
            let moving = n >= d.roll.safe_from && n < d.roll.safe_from + d.roll_move_frames;
            // It ends facing where it came from.
            f.velocity.x = if moving {
                -d.roll_speed * f.facing.sign()
            } else {
                Fx::ZERO
            };
            n >= d.roll.frames
        }
        _ => return Next::Other,
    };
    if over {
        set_action(f, Action::Idle);
        Next::Free
    } else {
        Next::Busy
    }
}

fn shield(f: &mut Fighter, buttons: u32, pressed: u32, c: &CharacterDef) {
    let s = &c.shield;
    if f.shield_stun > 0 {
        f.shield_stun -= 1;
        return;
    }
    let has = |b: u16| pressed & b as u32 != 0;
    if has(INPUT_ATTACK) {
        grab::start(f);
    } else if has(INPUT_JUMP) {
        set_action(f, Action::JumpSquat);
    } else if has(INPUT_DOWN) {
        f.velocity.x = Fx::ZERO;
        set_action(f, Action::SpotDodge);
    } else if has(INPUT_LEFT) != has(INPUT_RIGHT) {
        // Only new presses roll, not a direction held since before.
        f.facing = if has(INPUT_LEFT) {
            Facing::Right
        } else {
            Facing::Left
        };
        set_action(f, Action::Roll);
    } else if buttons & INPUT_SHIELD as u32 == 0 && f.action_frame >= s.min_frames {
        set_action(f, Action::ShieldDrop);
    } else {
        f.shield -= s.drain;
        if f.shield <= Fx::ZERO {
            break_shield(f, c);
        }
    }
}

/// Start an air dodge in the held direction (none: on the spot).
pub fn start_air_dodge(f: &mut Fighter, dir: i32, buttons: u32, c: &CharacterDef) {
    let up = (buttons & INPUT_UP as u32 != 0) as i32;
    let down = (buttons & INPUT_DOWN as u32 != 0) as i32;
    let y = up - down;
    let mut speed = c.dodge.air_speed;
    if dir != 0 && y != 0 {
        speed = speed * sin_deg(45);
    }
    f.velocity = Vec2Fx::new(speed * dir, speed * y);
    f.fast_falling = false;
    f.down_flick_frames = movement::USED_UP;
    set_action(f, Action::AirDodge);
}

/// One frame of an air dodge (velocity only). Ends in a helpless fall.
pub fn air_dodge(f: &mut Fighter, c: &CharacterDef) {
    let d = &c.dodge;
    protect(f, d.air);
    if f.action_frame < d.air_float_frames {
        f.velocity = Vec2Fx::new(f.velocity.x * d.air_decay, f.velocity.y * d.air_decay);
    } else {
        f.velocity.y = (f.velocity.y - c.gravity).max(-c.max_fall_speed);
    }
    if f.action_frame >= d.air.frames {
        set_action(f, Action::Helpless);
    }
}
