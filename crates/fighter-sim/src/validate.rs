//! Checks on character and stage files (spec 007, T-652): values the
//! simulation can't run with, or that surely are mistakes. All problems
//! are reported at once, each with the path of its field.

use std::fmt;

use crate::attack::{MoveDef, MoveInput};
use crate::defaults::{CharacterDef, PlatformKind, StageDef};
use crate::defense::DodgeTiming;
use crate::fx::{Fx, Vec2Fx};
use crate::grab::ThrowDef;
use crate::ledge::GetUp;
use crate::math::Aabb;

/// Longest any part of a move or state may take: 10 s.
const MAX_FRAMES: u16 = 600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Like `moves[3].hitboxes[0].damage`.
    pub field: String,
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.field, self.message)
    }
}

#[derive(Default)]
struct Checks(Vec<Problem>);

impl Checks {
    fn need(&mut self, ok: bool, field: impl Into<String>, message: impl Into<String>) {
        if !ok {
            self.0.push(Problem {
                field: field.into(),
                message: message.into(),
            });
        }
    }

    fn range(&mut self, field: impl Into<String>, value: Fx, lo: Fx, hi: Fx) {
        self.need(
            value >= lo && value <= hi,
            field,
            format!("{value} must be from {lo} to {hi}"),
        );
    }

    /// A speed or acceleration per frame: up to 1 (60 m/s).
    fn speed(&mut self, field: impl Into<String>, value: Fx) {
        self.range(field, value, Fx::ZERO, Fx::ONE);
    }

    fn frames(&mut self, field: impl Into<String>, value: u16, lo: u16) {
        self.need(
            value >= lo && value <= MAX_FRAMES,
            field,
            format!("{value} must be from {lo} to {MAX_FRAMES} frames"),
        );
    }

    /// A box or point relative to a fighter.
    fn near(&mut self, field: &str, at: Vec2Fx) {
        let far = Fx::from_int(10);
        self.need(
            at.x.abs() <= far && at.y.abs() <= far,
            field,
            "must be within 10 m of the fighter",
        );
    }

    fn area(&mut self, field: &str, area: &Aabb) {
        self.near(&format!("{field}.center"), area.center);
        self.near(&format!("{field}.half"), area.half);
        self.need(
            area.half.x > Fx::ZERO && area.half.y > Fx::ZERO,
            format!("{field}.half"),
            "both numbers must be above 0",
        );
    }

    /// Damage and launch, shared by hitboxes and throws.
    fn hit(&mut self, field: &str, damage: Fx, base: Fx, scaling: Fx) {
        let cap = Fx::from_int(200);
        self.range(format!("{field}.damage"), damage, Fx::ZERO, cap);
        self.speed(format!("{field}.base_knockback"), base);
        let tenth = Fx::from_ratio(1, 10);
        self.range(
            format!("{field}.knockback_scaling"),
            scaling,
            Fx::ZERO,
            tenth,
        );
    }

    fn dodge(&mut self, field: &str, t: &DodgeTiming) {
        self.frames(format!("{field}.frames"), t.frames, 1);
        self.frames(format!("{field}.safe_from"), t.safe_from, 1);
        self.need(
            t.safe_from as u32 + t.safe_frames as u32 <= t.frames as u32,
            format!("{field}.safe_frames"),
            "safe_from + safe_frames must not be more than frames",
        );
    }

    fn get_up(&mut self, field: &str, g: &GetUp) {
        self.frames(format!("{field}.frames"), g.frames, 1);
        self.need(
            g.rise_frames > 0 && g.rise_frames < g.move_frames && g.move_frames <= g.frames,
            format!("{field}.move_frames"),
            "need 0 < rise_frames < move_frames <= frames",
        );
        self.frames(
            format!("{field}.invulnerable_frames"),
            g.invulnerable_frames,
            0,
        );
        self.range(
            format!("{field}.distance"),
            g.distance,
            Fx::ZERO,
            Fx::from_int(5),
        );
    }

    fn throw(&mut self, field: &str, t: &ThrowDef) {
        self.frames(format!("{field}.frames"), t.frames, 1);
        self.need(
            t.release >= 1 && t.release < t.frames,
            format!("{field}.release"),
            "must be at least 1 and less than frames",
        );
        self.hit(field, t.damage, t.base_knockback, t.knockback_scaling);
        self.need(
            t.angle_deg > 0 && t.angle_deg < 180,
            format!("{field}.angle_deg"),
            "must be from 1 to 179: throws go upward",
        );
        let mut last = 0;
        for (i, (frame, at)) in t.path.iter().enumerate() {
            let field = format!("{field}.path[{i}]");
            self.need(
                *frame > last && *frame <= t.release,
                field.as_str(),
                "frames must go up, and end by release",
            );
            self.near(&field, *at);
            last = *frame;
        }
    }

    fn a_move(&mut self, field: &str, m: &MoveDef) {
        self.need(
            !m.name.is_empty(),
            format!("{field}.name"),
            "must not be empty",
        );
        self.frames(format!("{field}.startup"), m.startup, 1);
        self.frames(format!("{field}.active"), m.active, 1);
        self.frames(format!("{field}.recovery"), m.recovery, 0);
        self.frames(format!("{field}.landing_lag"), m.landing_lag, 0);
        self.need(
            m.aerial || m.input != MoveInput::Back,
            format!("{field}.input"),
            "back moves are only for the air",
        );
        self.need(
            !m.aerial || m.input != MoveInput::Ledge,
            format!("{field}.aerial"),
            "the ledge attack ends on the ground: must be false",
        );
        for (i, h) in m.hitboxes.iter().enumerate() {
            let field = format!("{field}.hitboxes[{i}]");
            self.need(
                h.first <= h.last && h.last < m.active,
                format!("{field}.last"),
                "need first <= last, and last less than the move's active",
            );
            self.area(&format!("{field}.aabb"), &h.aabb);
            self.hit(&field, h.damage, h.base_knockback, h.knockback_scaling);
            self.need(
                h.angle_deg < 360,
                format!("{field}.angle_deg"),
                "must be from 0 to 359",
            );
        }
    }
}

/// What is wrong with a character, if anything.
pub fn character(c: &CharacterDef) -> Vec<Problem> {
    let mut k = Checks::default();
    k.need(!c.name.is_empty(), "name", "must not be empty");
    for (field, speed) in [
        ("walk_speed", c.walk_speed),
        ("walk_start_speed", c.walk_start_speed),
        ("walk_accel", c.walk_accel),
        ("dash_speed", c.dash_speed),
        ("run_speed", c.run_speed),
        ("run_accel", c.run_accel),
        ("traction", c.traction),
        ("air_speed", c.air_speed),
        ("air_accel", c.air_accel),
        ("air_friction", c.air_friction),
        ("launch_drag", c.launch_drag),
        ("jump_velocity", c.jump_velocity),
        ("hop_velocity", c.hop_velocity),
        ("jump_boost", c.jump_boost),
        ("jump_max_speed", c.jump_max_speed),
        ("double_jump_velocity", c.double_jump_velocity),
        ("double_jump_speed", c.double_jump_speed),
        ("gravity", c.gravity),
        ("max_fall_speed", c.max_fall_speed),
        ("fast_fall_speed", c.fast_fall_speed),
        ("drop_speed", c.drop_speed),
    ] {
        k.speed(field, speed);
    }
    // Without these a fighter would slide or float for ever.
    for (field, value) in [
        ("traction", c.traction),
        ("gravity", c.gravity),
        ("max_fall_speed", c.max_fall_speed),
        ("fast_fall_speed", c.fast_fall_speed),
        ("jump_velocity", c.jump_velocity),
    ] {
        k.need(value > Fx::ZERO, field, "must be above 0");
    }
    k.need(
        c.walk_start_speed <= c.walk_speed,
        "walk_start_speed",
        "must not be more than walk_speed",
    );
    k.range("jump_carry", c.jump_carry, Fx::ZERO, Fx::from_int(2));
    let (light, heavy) = (Fx::from_ratio(1, 5), Fx::from_int(5));
    k.range("weight", c.weight, light, heavy);
    k.need(
        (1..=10).contains(&c.max_jumps),
        "max_jumps",
        "must be from 1 to 10",
    );
    for (field, n, lo) in [
        ("dash_frames", c.dash_frames, 1),
        ("dash_reverse_frames", c.dash_reverse_frames, 0),
        ("run_brake_frames", c.run_brake_frames, 1),
        ("run_turn_frames", c.run_turn_frames, 1),
        ("jumpsquat_frames", c.jumpsquat_frames, 1),
        ("landing_lag_frames", c.landing_lag_frames, 0),
        ("jump_frames", c.jump_frames, 1),
    ] {
        k.frames(field, n, lo);
    }
    for (field, ecb) in [("ecb_ground", c.ecb_ground), ("ecb_air", c.ecb_air)] {
        if let Some(problem) = ecb.problem() {
            k.need(false, field, problem);
        }
        k.near(field, Vec2Fx::new(ecb.half_width, ecb.top));
    }
    k.need(
        c.ecb_ground.bottom == Fx::ZERO,
        "ecb_ground.bottom",
        "must be 0",
    );
    k.area("hurtbox", &c.hurtbox);

    let s = &c.shield;
    let hundred = Fx::from_int(100);
    k.range("shield.max", s.max, Fx::ONE, Fx::from_int(1000));
    k.range("shield.drain", s.drain, Fx::ZERO, hundred);
    k.range("shield.regen", s.regen, Fx::ZERO, hundred);
    k.need(
        s.radius_empty >= Fx::ZERO
            && s.radius_empty <= s.radius_full
            && s.radius_full <= Fx::from_int(5),
        "shield.radius_full",
        "need 0 <= radius_empty <= radius_full <= 5",
    );
    k.near("shield.center_y", Vec2Fx::new(Fx::ZERO, s.center_y));
    k.need(
        s.stun_divisor >= 1,
        "shield.stun_divisor",
        "must be 1 or more",
    );
    k.speed("shield.push_base", s.push_base);
    k.speed("shield.push_scaling", s.push_scaling);
    k.need(
        s.after_break > Fx::ZERO && s.after_break <= s.max,
        "shield.after_break",
        "must be above 0 and not more than max",
    );
    for (field, n) in [
        ("shield.min_frames", s.min_frames),
        ("shield.drop_frames", s.drop_frames),
        ("shield.stun_base", s.stun_base),
        ("shield.dizzy_frames", s.dizzy_frames),
    ] {
        k.frames(field, n, 0);
    }

    let d = &c.dodge;
    k.dodge("dodge.spot", &d.spot);
    k.dodge("dodge.roll", &d.roll);
    k.dodge("dodge.air", &d.air);
    k.need(
        d.roll.safe_from as u32 + d.roll_move_frames as u32 <= d.roll.frames as u32,
        "dodge.roll_move_frames",
        "roll.safe_from + roll_move_frames must not be more than roll.frames",
    );
    k.speed("dodge.roll_speed", d.roll_speed);
    k.speed("dodge.air_speed", d.air_speed);
    k.range("dodge.air_decay", d.air_decay, Fx::ZERO, Fx::ONE);
    k.frames("dodge.air_float_frames", d.air_float_frames, 0);
    k.frames("dodge.landing_lag", d.landing_lag, 0);

    let g = &c.grab;
    k.frames("grab.startup", g.startup, 1);
    k.frames("grab.active", g.active, 1);
    k.frames("grab.recovery", g.recovery, 0);
    k.area("grab.reach", &g.reach);
    k.range(
        "grab.hold_distance",
        g.hold_distance,
        Fx::ZERO,
        Fx::from_int(5),
    );
    k.frames("grab.catch_frames", g.catch_frames, 1);
    k.frames("grab.pummel_frames", g.pummel_frames, 1);
    k.need(
        g.pummel_hit >= 1 && g.pummel_hit < g.pummel_frames,
        "grab.pummel_hit",
        "must be at least 1 and less than pummel_frames",
    );
    k.range("grab.pummel_damage", g.pummel_damage, Fx::ZERO, hundred);
    k.frames("grab.escape_base", g.escape_base, 1);
    k.range(
        "grab.escape_per_damage",
        g.escape_per_damage,
        Fx::ZERO,
        Fx::from_int(10),
    );
    k.frames("grab.escape_per_press", g.escape_per_press, 0);
    k.frames("grab.release_frames", g.release_frames, 1);
    k.speed("grab.release_speed", g.release_speed);
    k.throw("grab.forward", &g.forward);
    k.throw("grab.back", &g.back);
    k.throw("grab.up", &g.up);
    k.throw("grab.down", &g.down);

    let l = &c.ledge;
    for (field, reach) in [
        ("ledge.grab_out", l.grab_out),
        ("ledge.grab_down_min", l.grab_down_min),
        ("ledge.grab_down_max", l.grab_down_max),
        ("ledge.hang_out", l.hang_out),
        ("ledge.hang_down", l.hang_down),
    ] {
        k.range(field, reach, Fx::ZERO, Fx::from_int(5));
    }
    k.need(
        l.grab_down_min < l.grab_down_max,
        "ledge.grab_down_min",
        "must be less than grab_down_max",
    );
    for (field, n, lo) in [
        ("ledge.catch_frames", l.catch_frames, 1),
        ("ledge.invulnerable_frames", l.invulnerable_frames, 0),
        ("ledge.max_hang_frames", l.max_hang_frames, 1),
        ("ledge.cooldown_frames", l.cooldown_frames, 1),
    ] {
        k.frames(field, n, lo);
    }
    k.speed("ledge.jump_velocity", l.jump_velocity);
    k.speed("ledge.jump_speed", l.jump_speed);
    k.get_up("ledge.climb", &l.climb);
    k.get_up("ledge.roll", &l.roll);
    k.get_up("ledge.attack", &l.attack);

    k.need(c.moves.len() <= 64, "moves", "at most 64 moves");
    for aerial in [false, true] {
        k.need(
            c.moves
                .iter()
                .any(|m| m.aerial == aerial && m.input != MoveInput::Ledge),
            "moves",
            if aerial {
                "needs at least one move with \"aerial\": true"
            } else {
                "needs at least one move with \"aerial\": false"
            },
        );
    }
    for (i, m) in c.moves.iter().enumerate() {
        let field = format!("moves[{i}]");
        k.a_move(&field, m);
        let before = &c.moves[..i];
        k.need(
            before.iter().all(|b| b.name != m.name),
            format!("{field}.name"),
            format!("\"{}\" is used twice", m.name),
        );
        k.need(
            before
                .iter()
                .all(|b| (b.aerial, b.input) != (m.aerial, m.input)),
            format!("{field}.input"),
            "another move already has this input",
        );
        let total = m.startup as u32 + m.active as u32 + m.recovery as u32;
        if m.input == MoveInput::Ledge {
            k.need(
                total == l.attack.frames as u32,
                "ledge.attack.frames",
                format!("must be the length of \"{}\": {total}", m.name),
            );
        }
    }
    k.0
}

/// What is wrong with a stage, if anything.
pub fn stage(s: &StageDef) -> Vec<Problem> {
    let mut k = Checks::default();
    let far = Fx::from_int(200);
    let fits = |a: &Aabb| {
        a.half.x > Fx::ZERO
            && a.half.y > Fx::ZERO
            && [a.center.x, a.center.y, a.half.x, a.half.y]
                .iter()
                .all(|v| v.abs() <= far)
    };
    k.need(!s.name.is_empty(), "name", "must not be empty");
    k.need(
        fits(&s.blast_zone),
        "blast_zone",
        "half must be above 0, and everything within 200 m",
    );
    k.need(
        !s.platforms.is_empty() && s.platforms.len() <= 64,
        "platforms",
        "needs from 1 to 64 platforms",
    );
    k.need(
        s.platforms
            .first()
            .is_none_or(|p| p.kind == PlatformKind::Solid),
        "platforms[0].kind",
        "the first platform is the main one (with the ledges): must be \"solid\"",
    );
    for (i, p) in s.platforms.iter().enumerate() {
        k.need(
            fits(&p.rect),
            format!("platforms[{i}].rect"),
            "half must be above 0, and everything within 200 m",
        );
    }
    // The rest compares places, which needs them to be sane.
    if !k.0.is_empty() {
        return k.0;
    }
    let (lo, hi) = (s.blast_zone.min(), s.blast_zone.max());
    for (i, at) in s.spawns.iter().enumerate() {
        let field = format!("spawns[{i}]");
        k.need(
            at.x > lo.x && at.x < hi.x && at.y > lo.y && at.y < hi.y,
            field.as_str(),
            "must be inside blast_zone",
        );
        k.need(
            s.platforms.iter().any(|p| p.spans(at.x) && at.y >= p.top()),
            field.as_str(),
            "must be on or above a platform",
        );
    }
    k.0
}
