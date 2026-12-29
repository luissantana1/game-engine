//! Hits (spec 007, T-631 to T-633): reach, one hit per attack, trades,
//! damage, knockback, DI, hitlag, hitstun, invulnerability, combos.

use ecs_core::world::World;
use fighter_sim::combat::{active_hitboxes, hurtbox, knockback};
use fighter_sim::{
    Action, Facing, Fighter, Fx, HitboxDef, MoveDef, Rules, Vec2Fx, spawn_match, step,
};
use rollback_net::input::{
    INPUT_ATTACK, INPUT_DOWN, INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT, INPUT_UP,
};

const ATTACK: u32 = INPUT_ATTACK as u32;
const JUMP: u32 = INPUT_JUMP as u32;
const LEFT: u32 = INPUT_LEFT as u32;
const RIGHT: u32 = INPUT_RIGHT as u32;
const UP: u32 = INPUT_UP as u32;
const DOWN: u32 = INPUT_DOWN as u32;

fn r(n: i32, d: i32) -> Fx {
    Fx::from_ratio(n, d)
}

struct Game {
    world: World,
    ids: Vec<u64>,
    rules: Rules,
}

impl Game {
    /// Fighters standing at these x positions on the main platform, facing
    /// right, except player 1 (the second) who faces left.
    fn at(xs: &[Fx]) -> Game {
        let mut rules = Rules::default();
        rules.flow.countdown_frames = 0;
        rules.stage.platforms.truncate(1);
        let mut world = World::new();
        let ids = spawn_match(&mut world, xs.len() as u8, &rules);
        let mut g = Game { world, ids, rules };
        for (p, x) in xs.iter().enumerate() {
            g.edit(p, |f| {
                f.position.x = *x;
                f.facing = if p == 1 { Facing::Left } else { Facing::Right };
            });
        }
        g
    }

    /// Two fighters face to face, in range of every ground move.
    fn close() -> Game {
        Game::at(&[Fx::ZERO, r(2, 5)])
    }

    fn edit(&mut self, p: usize, change: impl FnOnce(&mut Fighter)) {
        change(self.world.get_mut::<Fighter>(self.ids[p]).unwrap());
    }

    fn f(&self, p: usize) -> Fighter {
        *self.world.get::<Fighter>(self.ids[p]).unwrap()
    }

    fn step(&mut self, buttons: &[u32]) {
        step(&mut self.world, buttons, &self.rules);
    }

    fn mv(&self, name: &str) -> MoveDef {
        let moves = &self.rules.characters[0].moves;
        moves.iter().find(|m| m.name == name).unwrap().clone()
    }

    /// Player 0 presses `buttons` once; steps until player 1 is hit.
    /// Player 1 holds `held` all along. Returns the frames it took.
    fn hit_with(&mut self, buttons: u32, held: u32) -> usize {
        let before = self.f(1).damage;
        for n in 0..60 {
            self.step(&[if n == 0 { buttons } else { 0 }, held]);
            if self.f(1).damage > before {
                return n;
            }
        }
        panic!("never hit");
    }

    /// Step out of hitlag; returns player 1 as it is launched.
    fn launch(&mut self, held: u32) -> Fighter {
        while self.f(1).hitlag > 0 {
            self.step(&[0, held]);
        }
        self.f(1)
    }
}

#[test]
fn a_hit_lands_on_the_first_active_frame_and_only_once() {
    for (buttons, name) in [
        (ATTACK, "jab"),
        (RIGHT | ATTACK, "forward_attack"),
        (DOWN | ATTACK, "down_attack"),
        (UP | ATTACK, "up_attack"),
    ] {
        let mut g = Game::close();
        let m = g.mv(name);
        assert_eq!(g.hit_with(buttons, 0), m.startup as usize, "{name}");
        assert_eq!(g.f(1).damage, m.hitboxes[0].damage);
        assert_eq!(g.f(1).action, Action::Hitstun);
        // Keep the target in reach for the rest of the move: no second hit.
        for _ in 0..m.total() + 20 {
            g.edit(1, |f| f.position = Vec2Fx::new(r(2, 5), Fx::ZERO));
            g.step(&[0, 0]);
        }
        assert_eq!(g.f(1).damage, m.hitboxes[0].damage, "{name}");
        // The next attack may hit again.
        g.hit_with(ATTACK, 0);
    }
}

#[test]
fn out_of_reach_or_behind_misses() {
    for x in [r(3, 2), r(-1, 2)] {
        let mut g = Game::at(&[Fx::ZERO, x]);
        for n in 0..40 {
            g.step(&[if n == 0 { ATTACK } else { 0 }, 0]);
        }
        assert_eq!(g.f(1).damage, Fx::ZERO, "at {x}");
    }
}

#[test]
fn hitboxes_mirror_and_are_only_out_on_their_frames() {
    let g = Game::close();
    let c = &g.rules.characters[0];
    for (i, m) in c.moves.iter().enumerate() {
        let at = |frame, facing| {
            let f = Fighter {
                action: Action::Attack { mv: i as u8 },
                action_frame: frame,
                facing,
                ..Default::default()
            };
            active_hitboxes(&f, c).map(|(a, _)| a).collect::<Vec<_>>()
        };
        for frame in 0..m.total() + 3 {
            let active = frame >= m.startup && frame < m.startup + m.active;
            let right = at(frame, Facing::Right);
            assert_eq!(!right.is_empty(), active, "{} frame {frame}", m.name);
            for (a, b) in right.iter().zip(at(frame, Facing::Left)) {
                assert_eq!(a.center.x, -b.center.x);
                assert_eq!((a.center.y, a.half), (b.center.y, b.half));
            }
        }
    }
    let f = g.f(1);
    let h = hurtbox(&f, c);
    assert_eq!((h.min().y, h.max().y), (Fx::ZERO, Fx::ONE));
}

#[test]
fn trades_hit_both_whoever_is_first() {
    let mut g = Game::close();
    for n in 0..4 {
        let b = if n == 0 { ATTACK } else { 0 };
        g.step(&[b, b]);
    }
    let (a, b) = (g.f(0), g.f(1));
    assert_eq!((a.action, b.action), (Action::Hitstun, Action::Hitstun));
    assert!(a.damage > Fx::ZERO);
    assert_eq!(
        (a.damage, a.hitlag, a.hitstun),
        (b.damage, b.hitlag, b.hitstun)
    );
    // Mirror images of each other.
    assert_eq!(a.velocity, Vec2Fx::new(-b.velocity.x, b.velocity.y));
    assert!(a.velocity.x < Fx::ZERO);
}

#[test]
fn the_strongest_of_two_simultaneous_launches_wins() {
    // Players 0 and 2 both hit player 1; swapping who has which move must
    // not change the launch speed.
    let run = |first: u32, second: u32| {
        let mut g = Game::at(&[Fx::ZERO, r(2, 5), Fx::ZERO]);
        let (jab, fwd) = (g.mv("jab").startup, g.mv("forward_attack").startup);
        for n in 0..=fwd {
            let press = |b: u32| {
                let at = if b == ATTACK { fwd - jab } else { 0 };
                if n == at { b } else { 0 }
            };
            g.step(&[press(first), 0, press(second)]);
        }
        g.f(1)
    };
    let a = run(ATTACK, RIGHT | ATTACK);
    let b = run(RIGHT | ATTACK, ATTACK);
    assert_eq!(a.damage, Fx::from_int(15));
    assert_eq!(b.damage, Fx::from_int(15));
    let gap = (a.velocity.length() - b.velocity.length()).abs();
    assert!(
        gap < r(1, 100),
        "{} vs {}",
        a.velocity.length(),
        b.velocity.length()
    );
}

#[test]
fn knockback_grows_with_damage_shrinks_with_weight_and_is_capped() {
    let g = Game::close();
    let h: HitboxDef = g.mv("forward_attack").hitboxes[0].clone();
    let rules = &g.rules.combat;
    let kb = |damage, weight| knockback(&h, Fx::from_int(damage), weight, rules);
    assert!(kb(0, Fx::ONE) == h.base_knockback);
    assert!(kb(50, Fx::ONE) > kb(10, Fx::ONE));
    assert!(kb(50, Fx::from_int(2)) < kb(50, Fx::ONE));
    assert_eq!(kb(999, Fx::ONE), rules.max_launch_speed);

    // The same hit throws a damaged fighter further.
    let speed = |damage| {
        let mut g = Game::close();
        g.edit(1, |f| f.damage = Fx::from_int(damage));
        g.hit_with(RIGHT | ATTACK, 0);
        let f = g.f(1);
        (f.velocity.length(), f.hitstun)
    };
    assert!(speed(100) > speed(0));
    assert!(speed(100).1 > speed(0).1);
}

#[test]
fn both_freeze_in_hitlag_then_the_target_flies_away_from_the_attacker() {
    let mut g = Game::close();
    g.hit_with(RIGHT | ATTACK, 0);
    let (a, t) = (g.f(0), g.f(1));
    assert_eq!(a.hitlag, 7, "3 + 12 / 3");
    assert_eq!(t.hitlag, 7);
    for _ in 0..7 {
        g.step(&[0, 0]);
        assert_eq!(g.f(0).action_frame, a.action_frame);
        assert_eq!(g.f(1).position, t.position);
    }
    g.step(&[0, 0]);
    assert_eq!(g.f(0).action_frame, a.action_frame + 1);
    let f = g.f(1);
    assert!(f.position.x > t.position.x && f.position.y > t.position.y);
    assert!(!f.grounded);
    assert_eq!(f.facing, Facing::Left, "faces who hit it");
}

#[test]
fn no_control_during_hitstun_then_free() {
    let mut g = Game::close();
    g.edit(1, |f| f.damage = Fx::from_int(60));
    g.hit_with(RIGHT | ATTACK, 0);
    let stun = g.f(1).hitstun;
    g.launch(0);
    for n in 0..stun {
        // Mash everything.
        g.step(&[0, if n % 2 == 0 { JUMP | ATTACK | LEFT } else { 0 }]);
        assert_eq!(g.f(1).action, Action::Hitstun, "frame {n}");
    }
    let before = g.f(1);
    assert!(!before.grounded, "still flying");
    g.step(&[0, 0]);
    assert_eq!(g.f(1).action, Action::Fall);
    // Launch speed isn't cut when control returns.
    assert!(g.f(1).velocity.x > before.velocity.x - r(1, 200));
    // One jump left: the ground jump is spent.
    g.step(&[0, JUMP]);
    assert_eq!((g.f(1).action, g.f(1).jumps_left), (Action::Jump, 0));
}

#[test]
fn di_bends_the_launch_but_hardly_changes_its_speed() {
    let launch = |held| {
        let mut g = Game::close();
        g.edit(1, |f| f.damage = Fx::from_int(80));
        g.hit_with(RIGHT | ATTACK, 0);
        let straight = g.f(1).velocity;
        (straight, g.launch(held).velocity)
    };
    let (straight, none) = launch(0);
    assert_eq!(straight, none);
    let speed = straight.length();
    let steeper = |a: Vec2Fx, b: Vec2Fx| a.y * b.x > b.y * a.x;
    // Up or back over the attacker: steeper. Down or away: flatter.
    for held in [UP, LEFT, UP | LEFT] {
        assert!(steeper(launch(held).1, straight), "{held:#x}");
    }
    for held in [DOWN, RIGHT, DOWN | RIGHT] {
        assert!(steeper(straight, launch(held).1), "{held:#x}");
    }
    for held in [
        UP,
        DOWN,
        LEFT,
        RIGHT,
        UP | LEFT,
        UP | RIGHT,
        DOWN | LEFT,
        DOWN | RIGHT,
    ] {
        let v = launch(held).1;
        let change = (v.length() - speed).abs();
        assert!(change < speed / 20, "{held:#x} changes speed by {change}");
        let push = (v - straight).length();
        assert!(push <= speed * Rules::default().combat.di_strength + r(1, 1000));
    }
}

#[test]
fn invulnerable_fighters_are_not_hit() {
    let mut g = Game::close();
    g.edit(1, |f| f.invulnerable = 60);
    for n in 0..30 {
        g.step(&[if n == 0 { ATTACK } else { 0 }, 0]);
    }
    assert_eq!(g.f(1).damage, Fx::ZERO);
    assert_eq!(g.f(1).invulnerable, 30);
}

#[test]
fn a_hard_hit_kills_and_the_respawn_is_fresh_and_invulnerable() {
    let mut g = Game::at(&[r(3, 1), r(17, 5)]);
    g.edit(1, |f| f.damage = Fx::from_int(150));
    g.hit_with(RIGHT | ATTACK, 0);
    let mut n = 0;
    while g.f(1).invulnerable == 0 {
        g.step(&[0, 0]);
        n += 1;
        assert!(n < 200, "never left the arena: {:?}", g.f(1));
    }
    let f = g.f(1);
    assert_eq!((f.damage, f.hitstun, f.action), (Fx::ZERO, 0, Action::Idle));
}

#[test]
fn a_light_hit_does_not_kill_from_the_centre() {
    let mut g = Game::close();
    g.hit_with(RIGHT | ATTACK, 0);
    for _ in 0..200 {
        g.step(&[0, 0]);
        assert_eq!(g.f(1).invulnerable, 0, "left the arena");
    }
    assert!(g.f(1).grounded);
}

#[test]
fn hits_on_a_stunned_target_count_as_a_combo() {
    let mut g = Game::close();
    g.hit_with(ATTACK, 0);
    assert_eq!(g.f(0).combo, 1);
    // Free the attacker at once, with the target still stunned.
    g.launch(0);
    g.edit(0, |f| f.action = Action::Idle);
    g.edit(1, |f| f.position = Vec2Fx::new(r(2, 5), Fx::ZERO));
    assert_eq!(g.f(1).action, Action::Hitstun);
    g.hit_with(ATTACK, 0);
    assert_eq!(g.f(0).combo, 2);
    // Recovered: a new combo.
    for _ in 0..120 {
        g.step(&[0, 0]);
    }
    g.edit(1, |f| f.position = Vec2Fx::new(r(2, 5), Fx::ZERO));
    g.hit_with(ATTACK, 0);
    assert_eq!(g.f(0).combo, 1);
}

#[test]
fn being_hit_cancels_the_targets_attack() {
    let mut g = Game::close();
    // Player 1 starts the slow move; player 0's jab comes out first.
    g.step(&[ATTACK, LEFT | ATTACK]);
    for _ in 0..40 {
        g.step(&[0, 0]);
    }
    assert!(g.f(1).damage > Fx::ZERO);
    assert_eq!(g.f(0).damage, Fx::ZERO);
}

#[test]
fn landing_during_hitstun_slides_on_until_it_ends() {
    let mut g = Game::close();
    g.edit(1, |f| {
        f.action = Action::Hitstun;
        f.hitstun = 40;
        f.position = Vec2Fx::new(Fx::ONE, r(1, 5));
        f.velocity = Vec2Fx::new(r(1, 20), Fx::ZERO);
        f.grounded = false;
    });
    for _ in 0..30 {
        g.step(&[0, 0]);
    }
    let f = g.f(1);
    assert!(f.grounded && f.action == Action::Hitstun);
    for _ in 0..11 {
        g.step(&[0, 0]);
    }
    assert_eq!(g.f(1).action, Action::Idle);
}

/// Player 0 in the air at the middle, player 1 at `x`, both falling from
/// rest side by side; player 0 attacks. Returns the target as launched and
/// the damage it took.
fn air_hit(x: Fx, buttons: u32) -> (Fighter, Fx) {
    let mut g = Game::at(&[Fx::ZERO, x]);
    for p in 0..2 {
        g.edit(p, |f| {
            f.position.y = Fx::from_int(4);
            f.grounded = false;
            f.action = Action::Fall;
        });
    }
    g.hit_with(buttons, 0);
    let damage = g.f(1).damage;
    (g.launch(0), damage)
}

#[test]
fn a_neutral_air_hits_both_sides_and_sends_each_away() {
    let (front, a) = air_hit(r(2, 5), ATTACK);
    let (behind, b) = air_hit(-r(2, 5), ATTACK);
    assert!(front.velocity.x > Fx::ZERO && behind.velocity.x < Fx::ZERO);
    assert_eq!((a, b), (Fx::from_int(8), Fx::from_int(8)));
}

#[test]
fn a_late_neutral_air_is_weaker() {
    let mut g = Game::at(&[Fx::ZERO, Fx::from_int(3)]);
    g.edit(0, |f| {
        f.position.y = Fx::from_int(4);
        f.grounded = false;
        f.action = Action::Fall;
    });
    let m = g.mv("neutral_air");
    // Nobody near for the strong frames, then someone runs into it.
    for n in 0..m.startup + 5 {
        g.step(&[if n == 0 { ATTACK } else { 0 }, 0]);
    }
    let at = g.f(0).position;
    g.edit(1, |f| {
        f.position = Vec2Fx::new(at.x + r(2, 5), at.y);
        f.grounded = false;
        f.action = Action::Fall;
    });
    g.step(&[0, 0]);
    assert_eq!(g.f(1).damage, Fx::from_int(5));
}

#[test]
fn the_new_attacks_do_their_jobs() {
    // The sweep pops up: more up than along.
    let mut g = Game::close();
    g.hit_with(DOWN | ATTACK, 0);
    let swept = g.launch(0).velocity;
    assert!(swept.y > swept.x * 2, "{swept:?}");
    // The forward air is the hardest-hitting aerial, and only in front.
    let (hard, _) = air_hit(r(1, 2), RIGHT | ATTACK);
    let (light, _) = air_hit(r(2, 5), ATTACK);
    assert!(hard.velocity.x > light.velocity.x);
    let m = g.mv("forward_air");
    let reach = m.hitboxes.iter().map(|h| h.aabb.min().x).min();
    assert!(reach > Some(Fx::ZERO));
}

#[test]
fn a_back_air_hits_only_behind_and_launches_away() {
    let (hit, _) = air_hit(-r(2, 5), LEFT | ATTACK);
    assert!(hit.velocity.x < Fx::ZERO && hit.velocity.y > Fx::ZERO);
    let (forward, _) = air_hit(r(1, 2), RIGHT | ATTACK);
    assert!(hit.velocity.x.abs() > forward.velocity.x.abs());
    // Someone in front is safe.
    let g = Game::close();
    for h in &g.mv("back_air").hitboxes {
        assert!(h.aabb.max().x < Fx::ZERO);
    }
}

/// Player 0 stomps player 1, whose feet are at `y`, from just above.
fn stomp(y: Fx, grounded: bool) -> Fighter {
    let mut g = Game::at(&[Fx::ZERO, Fx::ZERO]);
    // In the air both fall together, so start within reach.
    let above = if grounded { r(3, 2) } else { r(19, 20) };
    for (p, y) in [(0, y + above), (1, y)] {
        g.edit(p, |f| {
            f.position.y = y;
            f.grounded = p == 1 && grounded;
            if !f.grounded {
                f.action = Action::Fall;
            }
        });
    }
    g.hit_with(DOWN | ATTACK, 0);
    g.launch(0)
}

#[test]
fn a_down_air_drives_an_airborne_target_down() {
    let f = stomp(Fx::from_int(4), false);
    assert_eq!((f.velocity.x, f.grounded), (Fx::ZERO, false));
    assert!(f.velocity.y < Fx::ZERO);
}

#[test]
fn a_target_on_the_floor_bounces_up_from_a_down_air() {
    let f = stomp(Fx::ZERO, true);
    assert_eq!(f.velocity.x, Fx::ZERO);
    assert!(f.velocity.y > Fx::ZERO && !f.grounded);
}

#[test]
fn an_up_attack_sends_up_from_both_sides() {
    for x in [r(1, 4), -r(1, 4)] {
        let mut g = Game::at(&[Fx::ZERO, x]);
        g.hit_with(UP | ATTACK, 0);
        let v = g.launch(0).velocity;
        assert!(v.y > v.x.abs() * 5, "{x:?}: {v:?}");
    }
}
