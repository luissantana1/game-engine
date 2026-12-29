//! Shields and dodges (`fighter_sim::defense`).

use ecs_core::world::World;
use fighter_sim::defense::bubble;
use fighter_sim::{Action, Facing, Fighter, Fx, MoveDef, Rules, Vec2Fx, spawn_match, step};
use rollback_net::input::{
    INPUT_ATTACK, INPUT_DOWN, INPUT_DOWN_FLICK, INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT, INPUT_SHIELD,
};

const ATTACK: u32 = INPUT_ATTACK as u32;
const DOWN: u32 = (INPUT_DOWN | INPUT_DOWN_FLICK) as u32;
const JUMP: u32 = INPUT_JUMP as u32;
const LEFT: u32 = INPUT_LEFT as u32;
const RIGHT: u32 = INPUT_RIGHT as u32;
const SHIELD: u32 = INPUT_SHIELD as u32;

fn r(n: i32, d: i32) -> Fx {
    Fx::from_ratio(n, d)
}

struct Game {
    world: World,
    ids: Vec<u64>,
    rules: Rules,
}

impl Game {
    /// Player 0 at the middle facing right, player 1 in reach facing left.
    fn new() -> Game {
        let mut rules = Rules::default();
        rules.flow.countdown_frames = 0;
        rules.stage.platforms.truncate(1);
        let mut world = World::new();
        let ids = spawn_match(&mut world, 2, &rules);
        let mut g = Game { world, ids, rules };
        g.edit(0, |f| (f.position.x, f.facing) = (Fx::ZERO, Facing::Right));
        g.edit(1, |f| (f.position.x, f.facing) = (r(2, 5), Facing::Left));
        g
    }

    /// Player 1 is far away.
    fn alone() -> Game {
        let mut g = Game::new();
        g.edit(1, |f| f.position.x = Fx::from_int(-3));
        g
    }

    fn airborne() -> Game {
        let mut g = Game::alone();
        g.edit(0, |f| {
            f.position.y = Fx::from_int(4);
            f.grounded = false;
            f.action = Action::Fall;
        });
        g
    }

    fn edit(&mut self, p: usize, change: impl FnOnce(&mut Fighter)) {
        change(self.world.get_mut::<Fighter>(self.ids[p]).unwrap());
    }

    fn f(&self, p: usize) -> Fighter {
        *self.world.get::<Fighter>(self.ids[p]).unwrap()
    }

    fn run(&mut self, buttons: [u32; 2], frames: usize) -> Fighter {
        for _ in 0..frames {
            step(&mut self.world, &buttons, &self.rules);
        }
        self.f(0)
    }

    fn mv(&self, name: &str) -> MoveDef {
        let moves = &self.rules.characters[0].moves;
        moves.iter().find(|m| m.name == name).unwrap().clone()
    }

    /// Player 1 shields, player 0 attacks with `buttons`; returns player 1
    /// on the frame the hit lands.
    fn block(&mut self, buttons: u32) -> Fighter {
        self.run([0, SHIELD], 5);
        self.run([buttons, SHIELD], 1);
        for _ in 0..40 {
            if self.f(1).hitlag > 0 {
                return self.f(1);
            }
            self.run([0, SHIELD], 1);
        }
        panic!("never hit");
    }
}

#[test]
fn a_shield_stops_damage_and_wears_down() {
    let mut g = Game::new();
    let f = g.block(RIGHT | ATTACK);
    let max = g.rules.characters[0].shield.max;
    let hit = g.mv("forward_attack").hitboxes[0].damage;
    assert_eq!((f.damage, f.action), (Fx::ZERO, Action::Shield));
    assert!(f.shield < max - hit && f.shield > max - hit * 2);
    assert!(f.shield_stun > 0 && f.velocity.x > Fx::ZERO, "pushed away");
    // The attacker freezes too, and the same swing doesn't hit twice.
    assert!(g.f(0).hitlag > 0);
    let left = g.f(1).shield;
    g.run([0, SHIELD], 12);
    assert!(left - g.f(1).shield < hit);
}

#[test]
fn shield_stun_holds_the_defender() {
    let mut g = Game::new();
    let f = g.block(RIGHT | ATTACK);
    let frames = (f.hitlag + f.shield_stun) as usize;
    g.run([0, SHIELD], frames - 1);
    // A jump during the stun is ignored; after it, it comes out.
    g.run([0, SHIELD | JUMP], 1);
    assert_eq!(g.f(1).action, Action::Shield);
    g.run([0, SHIELD], 1);
    g.run([0, SHIELD | JUMP], 1);
    assert_eq!(g.f(1).action, Action::JumpSquat);
}

#[test]
fn a_shield_shrinks_while_held_and_regrows() {
    let mut g = Game::alone();
    g.run([SHIELD, 0], 1);
    let c = g.rules.characters[0].clone();
    let radius = |f: &Fighter| bubble(f, &c).unwrap().1;
    let (full, later) = (radius(&g.f(0)), radius(&g.run([SHIELD, 0], 60)));
    assert!(later < full);
    let worn = g.f(0).shield;
    let f = g.run([0, 0], 30);
    assert!(f.shield > worn && bubble(&f, &c).is_none());
    assert_eq!(g.run([0, 0], 600).shield, c.shield.max, "and no further");
}

#[test]
fn a_whole_shield_covers_the_body_and_a_small_one_leaves_the_feet() {
    let mut g = Game::new();
    g.block(DOWN | ATTACK);
    assert_eq!(g.f(1).damage, Fx::ZERO);
    let mut g = Game::new();
    g.edit(1, |f| f.shield = Fx::from_int(8));
    let f = g.block(DOWN | ATTACK);
    assert_eq!(f.action, Action::Hitstun, "swept under the shield");
    assert!(f.damage > Fx::ZERO);
}

#[test]
fn a_used_up_shield_breaks_and_leaves_the_fighter_dizzy() {
    // Held too long.
    let mut g = Game::alone();
    let d = g.rules.characters[0].shield.clone();
    let hold = (d.max / d.drain).to_int() as usize;
    assert_eq!(g.run([SHIELD, 0], hold - 10).action, Action::Shield);
    assert_eq!(g.run([SHIELD, 0], 20).action, Action::Dizzy);
    // No control until it is over.
    let at = g.f(0).action_frame;
    let f = g.run([JUMP | RIGHT, 0], (d.dizzy_frames - at) as usize - 1);
    assert_eq!(f.action, Action::Dizzy);
    assert_eq!(f.shield, d.after_break);
    g.run([0, 0], 1);
    assert_eq!(g.run([JUMP, 0], 1).action, Action::JumpSquat);
    // Or by a hit, without damage.
    let mut g = Game::new();
    g.edit(1, |f| f.shield = Fx::from_int(11));
    let f = g.block(RIGHT | ATTACK);
    assert_eq!((f.action, f.damage), (Action::Dizzy, Fx::ZERO));
}

#[test]
fn letting_go_takes_a_moment_but_a_jump_does_not() {
    let mut g = Game::alone();
    let d = g.rules.characters[0].shield.clone();
    g.run([SHIELD, 0], d.min_frames as usize + 1);
    assert_eq!(g.run([0, 0], 1).action, Action::ShieldDrop);
    let f = g.run([0, 0], d.drop_frames as usize - 1);
    assert_eq!(f.action, Action::ShieldDrop);
    assert!(matches!(
        g.run([ATTACK, 0], 1).action,
        Action::Attack { .. }
    ));
    let mut g = Game::alone();
    g.run([SHIELD, 0], 3);
    assert_eq!(g.run([SHIELD | JUMP, 0], 1).action, Action::JumpSquat);
}

#[test]
fn a_spot_dodge_avoids_a_hit_and_a_late_one_does_not() {
    for (delay, safe) in [(4, true), (22, false)] {
        let mut g = Game::new();
        g.run([0, SHIELD], 1);
        g.run([0, SHIELD | DOWN], 1);
        assert_eq!(g.f(1).action, Action::SpotDodge);
        g.run([0, 0], delay - 4);
        g.run([ATTACK, 0], 1); // a jab: hits 3 to 5 frames later
        g.run([0, 0], 5);
        assert_eq!(g.f(1).damage == Fx::ZERO, safe, "after {delay}");
    }
}

#[test]
fn a_roll_goes_past_the_attacker_and_faces_back() {
    let mut g = Game::alone();
    let start = g.run([SHIELD, 0], 3).position.x;
    let f = g.run([SHIELD | RIGHT, 0], 1);
    assert_eq!((f.action, f.facing), (Action::Roll, Facing::Left));
    let d = g.rules.characters[0].dodge.clone();
    let mut safe = 0;
    for _ in 0..d.roll.frames - 1 {
        safe += (g.run([RIGHT, 0], 1).invulnerable > 0) as u16;
    }
    assert_eq!(safe, d.roll.safe_frames);
    let f = g.f(0);
    assert_eq!(
        f.position.x - start,
        d.roll_speed * d.roll_move_frames as i32
    );
    // It stops at the edge.
    let edge = g.rules.stage.platforms[0].rect.max().x;
    g.edit(0, |f| f.position.x = edge - r(1, 2));
    g.run([0, 0], 10);
    g.run([SHIELD, 0], 1);
    g.run([SHIELD | RIGHT, 0], 1);
    let f = g.run([0, 0], 20);
    assert_eq!(
        (f.action, f.position.x, f.grounded),
        (Action::Roll, edge, true)
    );
}

#[test]
fn shield_and_a_direction_together_dodge_at_once() {
    assert_eq!(
        Game::alone().run([SHIELD | DOWN, 0], 1).action,
        Action::SpotDodge
    );
    assert_eq!(
        Game::alone().run([SHIELD | LEFT, 0], 1).action,
        Action::Roll
    );
    // A direction held since before doesn't roll: running into a shield.
    let mut g = Game::alone();
    g.run([RIGHT, 0], 20);
    assert_eq!(g.run([RIGHT | SHIELD, 0], 5).action, Action::Shield);
}

#[test]
fn an_air_dodge_bursts_that_way_then_falls_helpless() {
    let mut g = Game::airborne();
    let start = g.f(0).position;
    let f = g.run([SHIELD | RIGHT, 0], 1);
    assert_eq!((f.action, f.velocity.y), (Action::AirDodge, Fx::ZERO));
    let d = g.rules.characters[0].dodge.clone();
    let mut safe = 0;
    for _ in 0..d.air_float_frames - 1 {
        safe += (g.run([0, 0], 1).invulnerable > 0) as u16;
    }
    let f = g.f(0);
    assert!(safe >= d.air.safe_frames - 2);
    assert_eq!(f.position.y, start.y, "no gravity yet");
    assert!(f.position.x - start.x > Fx::ONE);
    let f = g.run([0, 0], (d.air.frames - d.air_float_frames + 1) as usize);
    assert_eq!(f.action, Action::Helpless);
    // No attack, jump or second dodge until it lands.
    for b in [ATTACK, JUMP, SHIELD] {
        assert_eq!(g.run([b, 0], 1).action, Action::Helpless);
    }
    while !g.f(0).grounded {
        g.run([0, 0], 1);
    }
    let f = g.f(0);
    assert_eq!((f.action, f.landing_lag), (Action::Landing, d.landing_lag));
}

#[test]
fn dodging_into_the_floor_slides() {
    let mut g = Game::alone();
    g.run([JUMP, 0], 1);
    while g.f(0).grounded {
        g.run([0, 0], 1);
    }
    let from = g.f(0).position.x;
    g.run([SHIELD | RIGHT | DOWN, 0], 1);
    let f = g.run([0, 0], 3);
    assert_eq!((f.action, f.invulnerable), (Action::Landing, 0));
    let f = g.run([0, 0], 20);
    assert_eq!(f.action, Action::Idle);
    assert!(f.position.x - from > r(1, 2), "{:?}", f.position.x - from);
}

#[test]
fn a_helpless_fighter_can_still_catch_a_ledge() {
    let mut g = Game::alone();
    let edge = g.rules.stage.platforms[0].rect.max().x;
    g.edit(0, |f| {
        f.position = Vec2Fx::new(edge + r(3, 10), Fx::ZERO);
        f.grounded = false;
        f.facing = Facing::Left;
        f.action = Action::Helpless;
    });
    for _ in 0..40 {
        if g.run([0, 0], 1).action == Action::LedgeHang {
            return;
        }
    }
    panic!("fell past it");
}
