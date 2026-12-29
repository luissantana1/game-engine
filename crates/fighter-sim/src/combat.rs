//! Hits (spec 007, T-631 to T-633): who hits whom this frame, and what it
//! does: damage, hitlag, knockback, directional influence and hitstun.

use std::cmp::Ordering;

use rollback_net::input::{INPUT_DOWN, INPUT_UP};

use crate::action::Action;
use crate::attack::{self, HitboxDef, MovePhase};
use crate::defaults::{CharacterDef, of};
use crate::defense;
use crate::fx::{Fx, Vec2Fx};
use crate::math::{Aabb, Facing, cos_deg, sin_deg};
use crate::movement;
use crate::state::Fighter;

/// Tuning shared by every character. Like the definitions, the same on
/// every peer and not rollback state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CombatRules {
    /// Hitstun frames per unit of launch speed (per frame).
    pub hitstun_factor: i32,
    /// How far full DI bends a launch: the sideways push, as a share of
    /// the launch speed.
    pub di_strength: Fx,
    /// Both fighters freeze for `hitlag_base + damage / hitlag_divisor`
    /// frames when a hit lands.
    pub hitlag_base: u16,
    pub hitlag_divisor: i32,
    /// Fastest launch, per frame.
    pub max_launch_speed: Fx,
    /// Damage stops counting up here.
    pub max_damage: Fx,
    /// Frames the ECB bottom point stays frozen after a launch (Melee: 5,
    /// against 10 for a jump).
    pub launch_lock_frames: u8,
    /// How much of a downward launch a target standing on the floor
    /// bounces back up with.
    pub floor_bounce: Fx,
    /// Frames a fighter can't be hit after respawning.
    pub respawn_invulnerable_frames: u16,
}

impl Default for CombatRules {
    fn default() -> Self {
        CombatRules {
            hitstun_factor: 220,
            di_strength: Fx::from_ratio(3, 10), // bends a launch by up to ~17 degrees
            hitlag_base: 3,
            hitlag_divisor: 3,
            max_launch_speed: Fx::HALF, // 30 m/s
            max_damage: Fx::from_int(999),
            launch_lock_frames: 5,
            floor_bounce: Fx::from_ratio(4, 5),
            respawn_invulnerable_frames: 120,
        }
    }
}

/// Where a fighter can be hit, in the world.
pub fn hurtbox(f: &Fighter, c: &CharacterDef) -> Aabb {
    c.hurtbox.mirrored(f.facing).translated(f.position)
}

/// The hitboxes a fighter has out this frame, in the world, in the move's
/// order.
pub fn active_hitboxes<'a>(
    f: &Fighter,
    c: &'a CharacterDef,
) -> impl Iterator<Item = (Aabb, &'a HitboxDef)> + use<'a> {
    let (facing, position, frame) = (f.facing, f.position, f.action_frame);
    attack::current(f, c)
        .filter(|m| m.phase(frame) == Some(MovePhase::Active))
        .into_iter()
        .flat_map(move |m| {
            let n = frame - m.startup;
            m.hitboxes
                .iter()
                .filter(move |h| h.first <= n && n <= h.last)
                .map(move |h| (h.aabb.mirrored(facing).translated(position), h))
        })
}

/// Launch speed of a hit on a fighter whose damage, including this hit, is
/// `damage`.
pub fn knockback(h: &HitboxDef, damage: Fx, weight: Fx, r: &CombatRules) -> Fx {
    launch_speed(h.base_knockback, h.knockback_scaling, damage, weight, r)
}

pub(crate) fn launch_speed(base: Fx, scaling: Fx, damage: Fx, weight: Fx, r: &CombatRules) -> Fx {
    (base + damage * scaling / weight).min(r.max_launch_speed)
}

/// Frames both sides of a hit of this damage freeze.
pub(crate) fn hitlag(damage: Fx, r: &CombatRules) -> u16 {
    r.hitlag_base + (damage / r.hitlag_divisor).to_int().max(0) as u16
}

/// Bend a launch with the held direction. Only the part of the stick
/// across the launch counts, as in Melee: it changes where the fighter
/// goes, hardly how fast.
fn apply_di(velocity: Vec2Fx, dir: i32, buttons: u32, r: &CombatRules) -> Vec2Fx {
    let up = (buttons & INPUT_UP as u32 != 0) as i32;
    let down = (buttons & INPUT_DOWN as u32 != 0) as i32;
    let (x, y) = (dir, up - down);
    // A diagonal is no stronger than one direction: 1/√2 = sin 45°.
    let unit = if x != 0 && y != 0 {
        sin_deg(45)
    } else {
        Fx::ONE
    };
    // (−vy, vx) is the launch turned a quarter: its length is the launch
    // speed, so the push is already in proportion.
    let across = Vec2Fx::new(-velocity.y, velocity.x);
    let speed = velocity.length();
    if speed == Fx::ZERO {
        return velocity;
    }
    let share = (across.x * x + across.y * y) / speed * unit;
    velocity + across * (share * r.di_strength)
}

/// One frame frozen in hitlag. When it ends, a launched fighter's DI is
/// read and it flies off.
pub fn tick_hitlag(f: &mut Fighter, buttons: u32, pressed: u32, c: &CharacterDef, r: &CombatRules) {
    movement::hold_down_flick(f, buttons, pressed);
    f.hitlag -= 1;
    if f.hitlag == 0 && f.action == Action::Hitstun {
        f.velocity = apply_di(f.velocity, movement::horizontal(buttons), buttons, r);
        if f.grounded && f.velocity.y > Fx::ZERO {
            f.grounded = false;
            f.jumps_left = f.jumps_left.min(c.max_jumps.saturating_sub(1));
            f.ecb_lock = r.launch_lock_frames;
        } else if f.grounded {
            f.velocity.y = Fx::ZERO; // slides along the floor
        }
    }
}

/// A hit decided against the frame's state, before any hit is applied.
struct Hit<'a> {
    attacker: usize,
    target: usize,
    hitbox: &'a HitboxDef,
    /// The target was still stunned: the hit continues a combo.
    combo: bool,
    /// It met the target's shield.
    blocked: bool,
}

/// Find and apply this frame's hits. `fighters` is in player order. All
/// hits are found first and applied after, so two fighters hitting each
/// other on the same frame both get hit, whoever is player 1.
pub fn resolve(fighters: &mut [Fighter], cast: &[CharacterDef], r: &CombatRules) {
    let mut hits: Vec<Hit> = Vec::new();
    for (a, attacker) in fighters.iter().enumerate() {
        for (t, target) in fighters.iter().enumerate() {
            if a == t
                || attacker.hit_mask & (1 << target.player) != 0
                || target.invulnerable > 0
                || target.action == Action::Defeated
            {
                continue;
            }
            let hurt = hurtbox(target, of(cast, target));
            let shield = defense::bubble(target, of(cast, target));
            let blocked = |area: &Aabb| shield.is_some_and(|s| defense::blocks(s, area));
            // The first box that touches is the one that counts. A shield
            // it touches stops it, whatever else it reaches.
            if let Some((area, hitbox)) = active_hitboxes(attacker, of(cast, attacker))
                .find(|(area, _)| blocked(area) || area.overlaps(&hurt))
            {
                hits.push(Hit {
                    attacker: a,
                    target: t,
                    hitbox,
                    combo: target.action == Action::Hitstun,
                    blocked: blocked(&area),
                });
            }
        }
    }

    // Hit by several fighters at once: all the damage counts, and the
    // strongest launch wins (the first in player order on a tie).
    let mut launched = vec![Fx::ZERO; fighters.len()];
    let facing: Vec<Facing> = fighters.iter().map(|f| f.facing).collect();
    let at: Vec<Fx> = fighters.iter().map(|f| f.position.x).collect();
    for hit in hits {
        let lag = hitlag(hit.hitbox.damage, r);

        let bit = 1 << fighters[hit.target].player;
        let a = &mut fighters[hit.attacker];
        a.hit_mask |= bit;
        a.hitlag = a.hitlag.max(lag);
        if hit.blocked {
            let away = match at[hit.target].cmp(&at[hit.attacker]) {
                Ordering::Less => -1,
                Ordering::Equal => facing[hit.attacker].sign(),
                Ordering::Greater => 1,
            };
            let t = &mut fighters[hit.target];
            let c = of(cast, t);
            t.hitlag = t.hitlag.max(lag);
            // (Another hit this frame may already have got through.)
            if t.action == Action::Shield {
                defense::block(t, hit.hitbox.damage, away, c);
            }
            continue;
        }
        a.combo = if hit.combo {
            a.combo.saturating_add(1)
        } else {
            1
        };

        let t = &mut fighters[hit.target];
        t.damage = (t.damage + hit.hitbox.damage).min(r.max_damage);
        t.hitlag = t.hitlag.max(lag);
        let kb = knockback(hit.hitbox, t.damage, of(cast, t).weight, r);
        if kb > launched[hit.target] {
            launched[hit.target] = kb;
            launch(t, kb, hit.hitbox.angle_deg, facing[hit.attacker], r);
        }
    }
}

/// Send `t` flying (once its hitlag ends).
pub(crate) fn launch(t: &mut Fighter, kb: Fx, angle_deg: u16, attacker: Facing, r: &CombatRules) {
    let angle = angle_deg as i32;
    t.velocity = Vec2Fx::new(cos_deg(angle) * kb * attacker.sign(), sin_deg(angle) * kb);
    if t.grounded && t.velocity.y < Fx::ZERO {
        t.velocity.y = -t.velocity.y * r.floor_bounce;
    }
    t.facing = attacker.flipped();
    t.hitstun = (kb * r.hitstun_factor).to_int().max(1) as u16;
    t.fast_falling = false;
    t.ledge_used = false;
    t.shield_stun = 0;
    t.down_flick_frames = movement::USED_UP;
    movement::set_action(t, Action::Hitstun);
}
