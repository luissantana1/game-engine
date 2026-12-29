//! Ledges (spec 007, T-641): catching, hanging, and the ways off.

use ecs_core::world::World;
use fighter_sim::{Action, Facing, Fighter, Fx, Rules, Vec2Fx, spawn_match, step};
use rollback_net::input::{
    INPUT_ATTACK, INPUT_DOWN, INPUT_DOWN_FLICK, INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT, INPUT_SHIELD,
    INPUT_UP,
};

const ATTACK: u32 = INPUT_ATTACK as u32;
const JUMP: u32 = INPUT_JUMP as u32;
const LEFT: u32 = INPUT_LEFT as u32;
const RIGHT: u32 = INPUT_RIGHT as u32;
const SHIELD: u32 = INPUT_SHIELD as u32;
const UP: u32 = INPUT_UP as u32;
const DOWN: u32 = (INPUT_DOWN | INPUT_DOWN_FLICK) as u32;

fn r(n: i32, d: i32) -> Fx {
    Fx::from_ratio(n, d)
}

struct Game {
    world: World,
    ids: Vec<u64>,
    rules: Rules,
}

impl Game {
    fn new(players: u8) -> Game {
        let mut rules = Rules::default();
        rules.flow.countdown_frames = 0;
        let mut world = World::new();
        let ids = spawn_match(&mut world, players, &rules);
        Game { world, ids, rules }
    }

    fn f(&self, p: usize) -> Fighter {
        *self.world.get::<Fighter>(self.ids[p]).unwrap()
    }

    fn edit(&mut self, p: usize, change: impl FnOnce(&mut Fighter)) {
        change(self.world.get_mut::<Fighter>(self.ids[p]).unwrap());
    }

    fn step(&mut self, buttons: &[u32]) {
        step(&mut self.world, buttons, &self.rules);
    }

    fn run(&mut self, buttons: &[u32], frames: usize) {
        for _ in 0..frames {
            self.step(buttons);
        }
    }

    /// Player `p` falling beside a ledge (the right one for x > 0), facing
    /// the stage, feet at the floor's height.
    fn falling(&mut self, p: usize, x: Fx) {
        self.edit(p, |f| {
            f.position = Vec2Fx::new(x, Fx::ZERO);
            f.velocity = Vec2Fx::new(Fx::ZERO, -r(1, 20));
            f.grounded = false;
            f.action = Action::Fall;
            f.jumps_left = 0;
            f.facing = if x > Fx::ZERO {
                Facing::Left
            } else {
                Facing::Right
            };
        });
    }

    /// One fighter hanging on the right ledge, just caught.
    fn hanging() -> Game {
        let mut g = Game::new(1);
        g.falling(0, r(43, 10));
        for _ in 0..30 {
            g.step(&[0]);
            if g.f(0).action == Action::LedgeHang {
                return g;
            }
        }
        panic!("never caught the ledge: {:?}", g.f(0));
    }

    /// Hanging and free to act.
    fn ready() -> Game {
        let mut g = Game::hanging();
        g.run(&[0], g.rules.characters[0].ledge.catch_frames as usize);
        assert_eq!(g.f(0).action, Action::LedgeHang);
        g
    }
}

#[test]
fn falling_beside_either_ledge_catches_it() {
    for (x, corner, facing) in [(43, 4, Facing::Left), (-43, -4, Facing::Right)] {
        let mut g = Game::new(1);
        g.falling(0, r(x, 10));
        g.run(&[0], 20);
        let (f, l) = (g.f(0), &g.rules.characters[0].ledge);
        assert_eq!((f.action, f.facing), (Action::LedgeHang, facing));
        let out = l.hang_out * -facing.sign();
        assert_eq!(
            f.position,
            Vec2Fx::new(Fx::from_int(corner) + out, -l.hang_down)
        );
        assert_eq!(f.velocity, Vec2Fx::ZERO);
        assert_eq!(
            f.jumps_left, g.rules.characters[0].max_jumps,
            "jumps refilled"
        );
        assert!(f.invulnerable > 0);
    }
}

#[test]
fn some_falls_do_not_catch_the_ledge() {
    let never = |x: Fx, buttons: u32, change: fn(&mut Fighter)| {
        let mut g = Game::new(1);
        g.falling(0, x);
        g.edit(0, change);
        for _ in 0..40 {
            g.step(&[buttons]);
            assert_ne!(g.f(0).action, Action::LedgeHang);
        }
    };
    let near = r(43, 10);
    never(near, DOWN, |_| ()); // holding down
    never(r(48, 10), 0, |_| ()); // too far out
    never(near, 0, |f| f.facing = Facing::Right); // facing away
    never(near, ATTACK | UP, |_| ()); // attacking
    never(near, 0, |f| {
        f.action = Action::Hitstun;
        f.hitstun = 60;
    });
}

#[test]
fn facing_away_a_direction_held_toward_the_stage_catches_it() {
    let mut g = Game::new(1);
    g.falling(0, r(43, 10));
    g.edit(0, |f| f.facing = Facing::Right);
    g.run(&[LEFT], 12);
    let f = g.f(0);
    assert_eq!((f.action, f.facing), (Action::LedgeHang, Facing::Left));
    // Still held: it doesn't climb by itself.
    g.run(&[LEFT], 60);
    assert_eq!(g.f(0).action, Action::LedgeHang);
}

#[test]
fn running_off_the_stage_does_not_catch_the_ledge_behind() {
    let mut g = Game::new(1);
    g.edit(0, |f| f.position.x = r(3, 1));
    g.step(&[RIGHT]);
    for _ in 0..80 {
        g.step(&[RIGHT]);
        assert_ne!(g.f(0).action, Action::LedgeHang);
    }
}

#[test]
fn toward_the_stage_or_up_climbs_onto_it() {
    for press in [LEFT, UP] {
        let mut g = Game::ready();
        g.step(&[press]);
        assert_eq!(g.f(0).action, Action::LedgeClimb);
        let l = g.rules.characters[0].ledge.clone();
        let mut last = g.f(0).position;
        for n in 1..l.climb.frames {
            g.step(&[0]);
            let f = g.f(0);
            assert_eq!(f.action, Action::LedgeClimb, "frame {n}");
            assert!(f.position.y >= last.y && f.position.x <= last.x);
            last = f.position;
        }
        g.step(&[0]);
        let f = g.f(0);
        assert_eq!((f.action, f.grounded), (Action::Idle, true));
        assert_eq!(
            f.position,
            Vec2Fx::new(Fx::from_int(4) - l.climb.distance, Fx::ZERO)
        );
        assert_eq!(f.jumps_left, g.rules.characters[0].max_jumps);
    }
}

#[test]
fn the_first_frame_after_a_climb_is_free_to_act() {
    let mut g = Game::ready();
    g.step(&[UP]);
    g.run(&[0], g.rules.characters[0].ledge.climb.frames as usize - 1);
    g.step(&[ATTACK]);
    assert!(matches!(g.f(0).action, Action::Attack { .. }));
}

#[test]
fn a_jump_off_the_ledge_reaches_the_stage_with_the_air_jump_left() {
    let mut g = Game::ready();
    g.step(&[JUMP]);
    let f = g.f(0);
    assert_eq!((f.action, f.jumps_left), (Action::Jump, 1));
    let mut top = f.position.y;
    for _ in 0..90 {
        g.step(&[LEFT]);
        top = top.max(g.f(0).position.y);
    }
    assert!(top > Fx::HALF, "rises over the floor: {top:?}");
    assert!(g.f(0).grounded, "landed on the stage");
}

#[test]
fn away_or_down_lets_go_and_the_ledge_cannot_be_caught_again_at_once() {
    for press in [RIGHT, DOWN] {
        let mut g = Game::ready();
        g.step(&[press]);
        let f = g.f(0);
        assert_eq!((f.action, f.jumps_left), (Action::Fall, 1));
        g.step(&[0]);
        assert!(!g.f(0).fast_falling);
        for _ in 0..g.rules.characters[0].ledge.cooldown_frames - 2 {
            g.edit(0, |f| f.position.y = -r(9, 10));
            g.step(&[0]);
            assert_eq!(g.f(0).action, Action::Fall);
        }
    }
}

#[test]
fn a_press_while_catching_is_remembered() {
    let catch = Game::new(1).rules.characters[0].ledge.catch_frames as usize;
    for (press, action) in [(JUMP, Action::Jump), (UP, Action::LedgeClimb)] {
        let mut g = Game::hanging();
        g.step(&[press]);
        g.run(&[0], catch - 2);
        assert_eq!(g.f(0).action, Action::LedgeHang, "not yet");
        g.step(&[0]);
        assert_eq!(g.f(0).action, action);
    }
}

#[test]
fn hanging_too_long_lets_go() {
    let mut g = Game::hanging();
    let max = g.rules.characters[0].ledge.max_hang_frames as usize;
    g.run(&[0], max - 1);
    assert_eq!(g.f(0).action, Action::LedgeHang);
    g.step(&[0]);
    assert_eq!(g.f(0).action, Action::Fall);
}

#[test]
fn catching_again_without_landing_gives_no_invulnerability() {
    let mut g = Game::hanging();
    g.run(&[0], 60);
    assert_eq!(g.f(0).invulnerable, 0);
    let again = |g: &mut Game| {
        g.edit(0, |f| f.ledge_cooldown = 0);
        g.falling(0, r(43, 10));
        g.run(&[0], 12);
        assert_eq!(g.f(0).action, Action::LedgeHang);
        g.f(0).invulnerable
    };
    assert_eq!(again(&mut g), 0);
    // Standing on the stage in between restores it.
    g.step(&[UP]);
    g.run(&[0], 80);
    assert!(g.f(0).grounded);
    assert!(again(&mut g) > 0);
}

#[test]
fn only_one_fighter_holds_a_ledge() {
    let mut g = Game::new(2);
    // Both arrive on the same frame: the closer one gets it.
    g.falling(0, r(44, 10));
    g.falling(1, r(42, 10));
    g.run(&[0, 0], 20);
    assert_eq!(g.f(1).action, Action::LedgeHang);
    assert_eq!(g.f(0).action, Action::Fall);
    // The other ledge is free.
    g.falling(0, r(-43, 10));
    g.run(&[0, 0], 20);
    assert_eq!(g.f(0).action, Action::LedgeHang);
}

#[test]
fn a_hanging_fighter_can_be_hit_off_once_the_invulnerability_ends() {
    for (wait, hit) in [(0, false), (60, true)] {
        let mut g = Game::new(2);
        g.falling(1, r(43, 10));
        g.run(&[0, 0], 12);
        assert_eq!(g.f(1).action, Action::LedgeHang);
        g.run(&[0, 0], wait);
        // The jab, thrown by a fighter beside the hanging one.
        let at = g.f(1).position - Vec2Fx::new(r(3, 10), Fx::ZERO);
        g.edit(0, |f| {
            f.position = at;
            f.facing = Facing::Right;
            f.grounded = true;
            f.action = Action::Attack { mv: 0 };
            f.action_frame = 3;
            f.hitlag = 0;
        });
        let mut w = g.f(0);
        w.position = at;
        let mut both = [w, g.f(1)];
        fighter_sim::combat::resolve(&mut both, &g.rules.characters, &g.rules.combat);
        assert_eq!(both[1].action == Action::Hitstun, hit);
        assert_eq!(both[1].ledge_used, !hit, "a hit restores it");
    }
}

#[test]
fn shield_rolls_onto_the_stage_past_whoever_waits() {
    let mut g = Game::hanging();
    let l = g.rules.characters[0].ledge.clone();
    g.run(&[0], l.catch_frames as usize);
    g.step(&[SHIELD]);
    assert_eq!(g.f(0).action, Action::LedgeRoll);
    for n in 1..l.roll.frames {
        g.step(&[0]);
        let f = g.f(0);
        assert_eq!(f.action, Action::LedgeRoll);
        assert_eq!(f.grounded, n >= l.roll.move_frames);
        if n < l.roll.invulnerable_frames {
            assert!(f.invulnerable > 0, "frame {n}");
        }
    }
    assert_eq!(g.f(0).invulnerable, 0, "open at the end");
    g.step(&[JUMP]);
    let f = g.f(0);
    let edge = g.rules.stage.platforms[0].rect.max().x;
    assert_eq!(f.action, Action::JumpSquat, "free at once");
    assert_eq!(f.position, Vec2Fx::new(edge - l.roll.distance, Fx::ZERO));
    assert_eq!((f.facing, f.jumps_left), (Facing::Left, 2));
}

#[test]
fn attack_gets_up_with_a_sweep() {
    let mut g = Game::new(2);
    let edge = g.rules.stage.platforms[0].rect.max().x;
    // Player 1 waits right at the edge.
    g.edit(1, |f| f.position.x = edge - r(7, 10));
    g.falling(0, edge + r(3, 10));
    while g.f(0).action != Action::LedgeHang {
        g.step(&[0]);
    }
    let c = g.rules.characters[0].clone();
    let mv = c.moves.iter().find(|m| m.name == "ledge_attack").unwrap();
    assert_eq!(mv.total(), c.ledge.attack.frames);
    g.run(&[0], c.ledge.catch_frames as usize);
    g.step(&[ATTACK]);
    assert!(matches!(g.f(0).action, Action::LedgeAttack { .. }));
    g.run(&[0], mv.startup as usize - 1);
    assert_eq!(g.f(1).damage, Fx::ZERO);
    assert!(g.f(0).invulnerable > 0);
    g.step(&[0]);
    let hit = g.f(1);
    assert_eq!(
        (hit.action, hit.damage),
        (Action::Hitstun, mv.hitboxes[0].damage)
    );
    assert!(g.f(0).grounded);
    g.run(&[0], 60);
    assert_eq!(g.f(1).damage, mv.hitboxes[0].damage, "once");
    let f = g.f(0);
    assert_eq!(f.action, Action::Idle);
    assert_eq!(f.position.x, edge - c.ledge.attack.distance);
    assert!(
        g.f(1).position.x < edge - r(3, 2),
        "sent away from the ledge"
    );
}

#[test]
fn the_ledge_attack_only_comes_from_a_ledge() {
    let mut g = Game::new(1);
    for buttons in [ATTACK, UP | ATTACK, DOWN | ATTACK, LEFT | ATTACK] {
        g.run(&[0], 90);
        g.step(&[buttons]);
        let mv = g.f(0).action.move_index().unwrap() as usize;
        assert_ne!(g.rules.characters[0].moves[mv].name, "ledge_attack");
    }
}
