//! Grabs and throws (`fighter_sim::grab`).

use ecs_core::world::World;
use fighter_sim::{
    Action, Facing, Fighter, Fx, Rules, ThrowDef, ThrowDir, Vec2Fx, spawn_match, step,
};
use rollback_net::input::{
    INPUT_ATTACK, INPUT_DOWN, INPUT_DOWN_FLICK, INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT, INPUT_SHIELD,
    INPUT_UP,
};

const ATTACK: u32 = INPUT_ATTACK as u32;
const DOWN: u32 = (INPUT_DOWN | INPUT_DOWN_FLICK) as u32;
const JUMP: u32 = INPUT_JUMP as u32;
const LEFT: u32 = INPUT_LEFT as u32;
const RIGHT: u32 = INPUT_RIGHT as u32;
const SHIELD: u32 = INPUT_SHIELD as u32;
const UP: u32 = INPUT_UP as u32;
const GRAB: u32 = SHIELD | ATTACK;

fn r(n: i32, d: i32) -> Fx {
    Fx::from_ratio(n, d)
}

struct Game {
    world: World,
    ids: Vec<u64>,
    rules: Rules,
}

impl Game {
    fn with(players: u8) -> Game {
        let mut rules = Rules::default();
        rules.flow.countdown_frames = 0;
        rules.stage.platforms.truncate(1);
        let mut world = World::new();
        let ids = spawn_match(&mut world, players, &rules);
        let mut g = Game { world, ids, rules };
        g.edit(0, |f| (f.position.x, f.facing) = (Fx::ZERO, Facing::Right));
        g.edit(1, |f| (f.position.x, f.facing) = (r(1, 2), Facing::Left));
        g
    }

    /// Player 0 at the middle facing right, player 1 in reach facing left.
    fn new() -> Game {
        Game::with(2)
    }

    /// Player 0 has just taken hold of player 1.
    fn holding() -> Game {
        let mut g = Game::new();
        g.grab(0);
        g
    }

    fn grab(&mut self, victim_buttons: u32) {
        self.run([GRAB, victim_buttons], 1);
        for _ in 0..12 {
            if self.f(0).action == Action::Hold {
                return;
            }
            self.run([0, victim_buttons], 1);
        }
        panic!("never caught: {:?}", self.f(0));
    }

    fn edit(&mut self, p: usize, change: impl FnOnce(&mut Fighter)) {
        change(self.world.get_mut::<Fighter>(self.ids[p]).unwrap());
    }

    fn f(&self, p: usize) -> Fighter {
        *self.world.get::<Fighter>(self.ids[p]).unwrap()
    }

    fn run(&mut self, buttons: [u32; 2], frames: usize) {
        for _ in 0..frames {
            step(&mut self.world, &buttons, &self.rules);
        }
    }

    /// Past the catch, throw with `button`; ends on the frame player 1 is
    /// let go.
    fn throw(&mut self, button: u32) {
        self.run([0, 0], self.rules.characters[0].grab.catch_frames as usize);
        self.run([button, 0], 1);
        for _ in 0..40 {
            if self.f(1).action == Action::Hitstun {
                return;
            }
            self.run([0, 0], 1);
        }
        panic!("never thrown: {:?}", self.f(0));
    }
}

#[test]
fn a_grab_beats_a_shield() {
    let mut g = Game::new();
    g.run([0, SHIELD], 5);
    g.grab(SHIELD);
    let (a, b) = (g.f(0), g.f(1));
    assert_eq!((a.action, b.action), (Action::Hold, Action::Grabbed));
    assert_eq!((a.partner, b.partner), (2, 1));
    let d = g.rules.characters[0].grab.hold_distance;
    assert_eq!(b.position, a.position + Vec2Fx::new(d, Fx::ZERO));
    assert_eq!((b.facing, b.damage), (Facing::Left, Fx::ZERO));
}

#[test]
fn attack_grabs_from_a_shield_or_together_with_it() {
    let mut g = Game::new();
    g.run([SHIELD, 0], 5);
    g.run([GRAB, 0], 1);
    assert_eq!(g.f(0).action, Action::Grab);
    let mut g = Game::new();
    g.run([GRAB | LEFT, 0], 1);
    assert_eq!((g.f(0).action, g.f(0).facing), (Action::Grab, Facing::Left));
    // Alone it still attacks.
    let mut g = Game::new();
    g.run([ATTACK, 0], 1);
    assert!(matches!(g.f(0).action, Action::Attack { .. }));
}

#[test]
fn a_missed_grab_leaves_the_grabber_open() {
    let mut g = Game::new();
    g.edit(1, |f| f.position.x = Fx::from_int(3));
    g.run([GRAB, 0], 1);
    let total = g.rules.characters[0].grab.total() as usize;
    g.run([JUMP, 0], total - 1);
    assert_eq!(g.f(0).action, Action::Grab);
    g.run([0, 0], 1);
    assert_eq!(g.f(0).action, Action::Idle);
}

#[test]
fn a_dodge_avoids_a_grab() {
    let mut g = Game::new();
    g.run([0, SHIELD], 3);
    g.run([GRAB, SHIELD], 1);
    g.run([0, SHIELD | DOWN], 1);
    g.run([0, 0], 12);
    assert_eq!(g.f(1).action, Action::SpotDodge);
    assert_eq!(g.f(0).action, Action::Grab);
}

#[test]
fn a_grab_stops_at_an_edge() {
    let mut g = Game::new();
    let edge = g.rules.stage.platforms[0].rect.max().x;
    g.edit(0, |f| f.position.x = edge - r(1, 10));
    g.edit(0, |f| f.velocity.x = r(6, 100));
    g.run([GRAB, 0], 1);
    g.run([0, 0], 10);
    let f = g.f(0);
    assert_eq!((f.action, f.position.x), (Action::Grab, edge));
}

#[test]
fn attack_hits_the_held_fighter() {
    let mut g = Game::holding();
    let d = g.rules.characters[0].grab.clone();
    g.run([0, 0], d.catch_frames as usize);
    g.run([ATTACK, 0], 1);
    assert_eq!(g.f(0).action, Action::Pummel);
    g.run([0, 0], d.pummel_frames as usize);
    assert_eq!(
        (g.f(0).action, g.f(1).action),
        (Action::Hold, Action::Grabbed)
    );
    assert_eq!(g.f(1).damage, d.pummel_damage, "once");
}

#[test]
fn each_direction_throws_that_way() {
    // (button, throw, sideways, damage dealt)
    for (button, dir, side) in [
        (RIGHT, ThrowDir::Forward, 1),
        (LEFT, ThrowDir::Back, -1),
        (UP, ThrowDir::Up, 0),
        (DOWN, ThrowDir::Down, 1),
    ] {
        let mut g = Game::holding();
        let t: ThrowDef = g.rules.characters[0].grab.throw(dir).clone();
        g.run([0, 0], g.rules.characters[0].grab.catch_frames as usize);
        g.run([button, 0], 1);
        assert_eq!(g.f(0).action, Action::Throw { dir });
        assert_eq!(g.f(1).action, Action::Thrown);
        g.run([0, 0], t.release as usize);
        let (a, b) = (g.f(0), g.f(1));
        assert_eq!((b.action, b.damage), (Action::Hitstun, t.damage), "{dir:?}");
        assert_eq!((a.partner, b.partner, a.combo), (0, 0, 1));
        assert!(b.velocity.y > Fx::ZERO, "{dir:?}");
        // It flies that way, and the thrower is free soon after.
        let from = b.position;
        g.run([0, 0], (b.hitlag + 12) as usize);
        let moved = g.f(1).position - from;
        assert!(moved.y > r(1, 20), "{dir:?} {moved:?}");
        match side {
            0 => assert!(moved.x.abs() < r(1, 10), "{dir:?} {moved:?}"),
            s => assert!(moved.x * s > r(1, 10), "{dir:?} {moved:?}"),
        }
        g.run([0, 0], (t.frames - t.release) as usize);
        assert_eq!(g.f(0).action, Action::Idle, "{dir:?}");
    }
}

#[test]
fn a_direction_pressed_while_catching_throws_when_free() {
    let mut g = Game::holding();
    g.run([LEFT, 0], 2);
    assert_eq!(g.f(0).action, Action::Hold);
    g.run([0, 0], g.rules.characters[0].grab.catch_frames as usize);
    assert_eq!(
        g.f(0).action,
        Action::Throw {
            dir: ThrowDir::Back
        }
    );
    // One held since before the grab does nothing.
    let mut g = Game::new();
    g.edit(0, |f| f.position.x = -Fx::ONE);
    g.run([RIGHT, 0], 5);
    g.run([RIGHT | GRAB, 0], 1);
    g.run([RIGHT, 0], 25);
    assert_eq!(g.f(0).action, Action::Hold);
}

#[test]
fn the_held_fighter_breaks_free_sooner_by_pressing_and_later_when_hurt() {
    let escape = |damage: i32, mash: bool| {
        let mut g = Game::new();
        g.edit(1, |f| f.damage = Fx::from_int(damage));
        g.grab(0);
        for n in 1..400 {
            let b = if mash && n % 6 < 3 { JUMP } else { 0 };
            g.run([0, b], 1);
            if g.f(1).action != Action::Grabbed {
                let (a, b) = (g.f(0), g.f(1));
                assert_eq!(a.action, Action::GrabRelease);
                assert_eq!(b.action, Action::GrabRelease);
                assert!(a.velocity.x < Fx::ZERO && b.velocity.x > Fx::ZERO);
                assert_eq!((a.partner, b.partner), (0, 0));
                g.run([0, 0], g.rules.characters[0].grab.release_frames as usize);
                assert_eq!(g.f(0).action, Action::Idle);
                assert_eq!(g.f(1).action, Action::Idle);
                return n;
            }
        }
        panic!("held for ever");
    };
    let plain = escape(0, false);
    assert_eq!(plain, Game::new().rules.characters[0].grab.escape_base);
    assert!(escape(0, true) < plain * 2 / 3);
    assert_eq!(escape(80, false), plain + 80);
}

#[test]
fn grabbing_each_other_pushes_both_off() {
    let mut g = Game::new();
    g.run([GRAB, GRAB], 1);
    g.run([0, 0], 8);
    for p in [0, 1] {
        assert_eq!(g.f(p).action, Action::GrabRelease);
        assert_eq!(g.f(p).partner, 0);
    }
}

#[test]
fn a_third_fighter_can_break_a_hold() {
    let mut g = Game::with(3);
    // Player 2 behind the holder: a hit on the holder frees player 1.
    g.edit(2, |f| (f.position.x, f.facing) = (r(-2, 5), Facing::Right));
    g.grab(0);
    let step3 = |g: &mut Game, b: u32| step(&mut g.world, &[0, 0, b], &g.rules);
    step3(&mut g, ATTACK);
    for _ in 0..6 {
        step3(&mut g, 0);
    }
    assert_eq!(g.f(0).action, Action::Hitstun);
    assert_eq!(g.f(1).action, Action::GrabRelease);
    assert_eq!((g.f(0).partner, g.f(1).partner), (0, 0));
}

#[test]
fn a_throw_over_the_edge_leaves_the_target_off_the_stage() {
    let mut g = Game::new();
    let edge = g.rules.stage.platforms[0].rect.max().x;
    g.edit(0, |f| f.position.x = edge - r(1, 10));
    g.edit(1, |f| (f.position.x, f.damage) = (edge, Fx::from_int(60)));
    g.grab(0);
    assert!(g.f(1).position.x > edge, "held out over the drop");
    g.throw(RIGHT);
    let mut stocks = g.f(1).stocks;
    for _ in 0..300 {
        g.run([0, 0], 1);
        stocks = stocks.min(g.f(1).stocks);
    }
    assert_eq!(stocks, g.f(0).stocks - 1);
    // Breaking free there falls.
    let mut g = Game::new();
    g.edit(0, |f| f.position.x = edge - r(1, 10));
    g.edit(1, |f| f.position.x = edge);
    g.grab(0);
    g.run([0, 0], g.rules.characters[0].grab.escape_base as usize + 3);
    assert_eq!((g.f(1).grounded, g.f(1).action), (false, Action::Fall));
}

#[test]
fn how_far_throws_send() {
    // Printed with --nocapture, for tuning; checks only the order.
    let distance = |button: u32, damage: i32| {
        let mut g = Game::new();
        g.edit(1, |f| f.damage = Fx::from_int(damage));
        g.grab(0);
        g.throw(button);
        let mut top = Fx::ZERO;
        let stun = g.f(1).hitstun;
        for _ in 0..300 {
            g.run([0, 0], 1);
            top = top.max(g.f(1).position.y);
            if g.f(1).grounded && g.f(1).hitlag == 0 || g.f(1).stocks < 3 {
                break;
            }
        }
        let f = g.f(1);
        let x = f.position.x.abs();
        println!(
            "{button:3} at {damage}%: x {x:?} top {top:?} stun {stun} out {}",
            f.stocks < 3
        );
        (x, top)
    };
    for d in [0, 50, 100] {
        let all = [RIGHT, LEFT, UP, DOWN].map(|b| distance(b, d));
        assert!(all[2].1 > all[3].1, "up is higher than down");
        assert!(all[3].0 < Fx::from_int(2), "down stays close");
    }
}

#[test]
fn a_fighter_freed_in_the_middle_of_a_throw_falls() {
    let mut g = Game::with(3);
    g.grab(0);
    g.run([0, 0], g.rules.characters[0].grab.catch_frames as usize);
    g.run([UP, 0], 1);
    while g.f(1).position.y < r(3, 10) {
        g.run([0, 0], 1);
    }
    assert_eq!(g.f(1).action, Action::Thrown);
    // The thrower is hit.
    g.edit(0, |f| (f.action, f.hitstun) = (Action::Hitstun, 20));
    g.run([0, 0], 1);
    let freed = g.f(1);
    assert_eq!((freed.action, freed.grounded), (Action::Fall, false));
    assert!(freed.position.y > r(2, 10), "{:?}", freed.position);
    g.run([0, 0], 40);
    assert!(g.f(1).grounded);
}
