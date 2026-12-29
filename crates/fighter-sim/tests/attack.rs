//! Attacks (spec 007, T-621 and T-622): frame data, move choice, movement
//! during attacks, and landing out of an aerial.

use ecs_core::world::World;
use fighter_sim::attack::{current, select_move};
use fighter_sim::{
    Action, Facing, Fighter, Fx, MoveDef, MovePhase, Rules, Vec2Fx, spawn_match, step,
};
use rollback_net::input::{
    INPUT_ATTACK, INPUT_DOWN, INPUT_DOWN_FLICK, INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT, INPUT_UP,
};

const ATTACK: u32 = INPUT_ATTACK as u32;
const JUMP: u32 = INPUT_JUMP as u32;
const LEFT: u32 = INPUT_LEFT as u32;
const RIGHT: u32 = INPUT_RIGHT as u32;
const UP: u32 = INPUT_UP as u32;
const DOWN: u32 = (INPUT_DOWN | INPUT_DOWN_FLICK) as u32;

struct Game {
    world: World,
    id: u64,
    rules: Rules,
}

impl Game {
    /// One fighter on the main platform alone.
    fn new() -> Game {
        let mut rules = Rules::default();
        rules.stage.platforms.truncate(1);
        let mut world = World::new();
        let id = spawn_match(&mut world, 1, &rules)[0];
        Game { world, id, rules }
    }

    /// One fighter high in the air, falling from rest.
    fn airborne() -> Game {
        let mut g = Game::new();
        let f = g.world.get_mut::<Fighter>(g.id).unwrap();
        f.position = Vec2Fx::new(Fx::ZERO, Fx::from_int(5));
        f.grounded = false;
        g.run(0, 1);
        g
    }

    fn run(&mut self, buttons: u32, frames: usize) -> Fighter {
        for _ in 0..frames {
            step(&mut self.world, &[buttons], &self.rules);
        }
        self.fighter()
    }

    fn fighter(&self) -> Fighter {
        *self.world.get::<Fighter>(self.id).unwrap()
    }

    fn name(&self) -> Option<String> {
        current(&self.fighter(), &self.rules.characters[0]).map(|m| m.name.clone())
    }

    fn mv(&self, name: &str) -> MoveDef {
        let moves = &self.rules.characters[0].moves;
        moves.iter().find(|m| m.name == name).unwrap().clone()
    }

    /// Step until the fighter lands; returns it on its landing frame.
    fn until_landing(&mut self, buttons: u32) -> Fighter {
        for _ in 0..300 {
            let f = self.run(buttons, 1);
            if f.grounded {
                return f;
            }
        }
        panic!("never landed");
    }
}

#[test]
fn phases_split_the_move_at_exact_frames() {
    for m in &Rules::default().characters[0].moves {
        assert!(m.startup > 0 && m.active > 0 && m.recovery > 0, "{m:?}");
        let phases: Vec<_> = (0..m.total()).map(|n| m.phase(n).unwrap()).collect();
        let count = |p| phases.iter().filter(|q| **q == p).count() as u16;
        assert_eq!(count(MovePhase::Startup), m.startup);
        assert_eq!(count(MovePhase::Active), m.active);
        assert_eq!(count(MovePhase::Recovery), m.recovery);
        assert_eq!(m.phase(m.startup - 1), Some(MovePhase::Startup));
        assert_eq!(m.phase(m.startup), Some(MovePhase::Active));
        assert_eq!(m.phase(m.startup + m.active), Some(MovePhase::Recovery));
        assert_eq!(m.phase(m.total()), None);
    }
}

#[test]
fn a_ground_attack_lasts_its_total_then_the_fighter_is_free() {
    let mut g = Game::new();
    let total = g.mv("jab").total() as usize;
    let f = g.run(ATTACK, 1);
    assert_eq!((f.action, f.action_frame), (Action::Attack { mv: 0 }, 0));
    let f = g.run(0, total - 1);
    assert_eq!(f.action_frame as usize, total - 1);
    assert!(matches!(f.action, Action::Attack { .. }));
    // Free on the very next frame: a jump pressed then comes out.
    assert_eq!(g.run(JUMP, 1).action, Action::JumpSquat);
}

#[test]
fn direction_and_ground_or_air_pick_the_move() {
    for (buttons, name) in [
        (0, "jab"),
        (RIGHT, "forward_attack"),
        (LEFT, "forward_attack"),
        (UP, "up_attack"),
        (UP | RIGHT, "up_attack"),
        (DOWN, "down_attack"),
        (DOWN | RIGHT, "down_attack"),
    ] {
        let mut g = Game::new();
        g.run(buttons | ATTACK, 1);
        assert_eq!(g.name().as_deref(), Some(name), "ground {buttons:#x}");
    }
    for (buttons, name) in [
        (0, "neutral_air"),
        (UP, "up_air"),
        (RIGHT, "forward_air"),
        (LEFT, "back_air"),
        (UP | RIGHT, "up_air"),
        (DOWN, "down_air"),
        (DOWN | LEFT, "down_air"),
    ] {
        let mut g = Game::airborne();
        let f = g.run(buttons | ATTACK, 1);
        assert!(matches!(f.action, Action::Aerial { .. }));
        assert_eq!(g.name().as_deref(), Some(name), "air {buttons:#x}");
    }
    assert_eq!(select_move(&[], false, 0, Facing::Right, 0), None);
    // Back depends on the facing.
    let mut g = Game::airborne();
    g.world.get_mut::<Fighter>(g.id).unwrap().facing = Facing::Left;
    g.run(RIGHT | ATTACK, 1);
    assert_eq!(g.name().as_deref(), Some("back_air"));
    // Without a back move, a side held in the air is the forward one.
    let mut moves = g.rules.characters[0].moves.clone();
    moves.retain(|m| m.name != "back_air");
    let i = select_move(&moves, true, -1, Facing::Right, 0).unwrap();
    assert_eq!(moves[i as usize].name, "forward_air");
}

#[test]
fn a_character_without_moves_ignores_the_button() {
    let mut g = Game::new();
    g.rules.characters[0].moves.clear();
    let f = g.run(ATTACK, 1);
    assert_eq!((f.action, f.attack_id), (Action::Idle, 0));
}

#[test]
fn a_forward_attack_turns_to_the_held_side_but_an_aerial_does_not() {
    let mut g = Game::new();
    assert_eq!(g.fighter().facing, Facing::Right);
    assert_eq!(g.run(LEFT | ATTACK, 1).facing, Facing::Left);
    let mut g = Game::airborne();
    let facing = g.fighter().facing;
    let away = if facing == Facing::Right { LEFT } else { RIGHT };
    assert_eq!(g.run(away | ATTACK, 1).facing, facing);
}

#[test]
fn ground_attacks_ignore_movement_jumps_and_more_attacks() {
    let mut g = Game::new();
    let start = g.run(ATTACK, 1);
    for buttons in [RIGHT, LEFT | JUMP, ATTACK, DOWN, RIGHT | ATTACK] {
        let f = g.run(buttons, 1);
        assert_eq!(f.action, start.action);
        assert_eq!(f.position, start.position);
        assert_eq!((f.facing, f.attack_id), (start.facing, start.attack_id));
    }
}

#[test]
fn holding_attack_does_not_repeat_and_presses_count_up() {
    let mut g = Game::new();
    let f = g.run(ATTACK, 60);
    assert_eq!((f.action, f.attack_id), (Action::Idle, 1));
    g.run(0, 1);
    assert_eq!(g.run(ATTACK, 1).attack_id, 2);
    // Pressed again on the first free frame: straight into another jab.
    let total = g.mv("jab").total() as usize;
    g.run(0, total - 1);
    let f = g.run(ATTACK, 1);
    assert_eq!((f.attack_id, f.action_frame), (3, 0));
}

#[test]
fn an_attack_out_of_a_run_slides_to_a_stop() {
    let mut g = Game::new();
    let run = g.run(RIGHT, 20);
    assert_eq!(run.action, Action::Run);
    let traction = g.rules.characters[0].traction;
    let f = g.run(RIGHT | ATTACK, 1);
    assert_eq!(g.name().as_deref(), Some("forward_attack"));
    assert_eq!(f.velocity.x, run.velocity.x - traction);
    let f = g.run(RIGHT, 10);
    assert_eq!(f.velocity.x, run.velocity.x - traction * 11);
    let f = g.run(RIGHT, 20);
    assert_eq!(f.velocity.x, Fx::ZERO);
    assert!(f.position.x > run.position.x);
}

#[test]
fn sliding_off_an_edge_cancels_a_ground_attack() {
    let mut g = Game::new();
    g.run(RIGHT, 20);
    let edge = g.rules.stage.platforms[0].rect.max().x;
    g.world.get_mut::<Fighter>(g.id).unwrap().position.x = edge - Fx::from_ratio(1, 10);
    let f = g.run(RIGHT | ATTACK, 4);
    assert_eq!((f.grounded, f.action), (false, Action::Fall));
}

#[test]
fn an_aerial_keeps_gravity_drift_and_fast_fall_but_not_jumps() {
    let mut g = Game::airborne();
    let start = g.run(UP | ATTACK, 1);
    let f = g.run(RIGHT, 2);
    assert!(f.velocity.x > start.velocity.x && f.velocity.y < start.velocity.y);
    let f = g.run(RIGHT | JUMP, 1);
    assert_eq!(f.jumps_left, start.jumps_left);
    assert!(matches!(f.action, Action::Aerial { .. }));
    let f = g.run(DOWN, 1);
    assert!(f.fast_falling && matches!(f.action, Action::Aerial { .. }));
    // Over in the air: falls on (still fast) and may jump.
    let left = g.mv("up_air").total() - f.action_frame;
    let f = g.run(0, left as usize);
    assert_eq!((f.action, f.fast_falling), (Action::Fall, true));
    assert_eq!(g.run(JUMP, 1).action, Action::Jump);
}

#[test]
fn landing_cuts_an_aerial_into_its_own_landing_lag() {
    let mut g = Game::airborne();
    g.world.get_mut::<Fighter>(g.id).unwrap().position.y = Fx::HALF;
    g.run(UP | ATTACK, 1);
    let f = g.until_landing(0);
    let lag = g.mv("up_air").landing_lag;
    assert_eq!((f.action, f.landing_lag), (Action::Landing, lag));
    assert!(lag > g.rules.characters[0].landing_lag_frames);
    assert_eq!(g.run(0, lag as usize - 1).action, Action::Landing);
    assert_eq!(g.run(0, 1).action, Action::Idle);
    // The next plain landing has the normal lag again.
    g.run(JUMP, 1);
    g.run(0, 5);
    let f = g.until_landing(0);
    assert_eq!(f.landing_lag, g.rules.characters[0].landing_lag_frames);
}

#[test]
fn aerials_right_out_of_a_short_hop() {
    for (dir, name, finishes) in [
        (UP, "up_air", true),
        (0, "neutral_air", true),
        (RIGHT, "forward_air", false), // the heavy one lands in its lag
    ] {
        let mut g = Game::new();
        g.run(JUMP, 1);
        while g.fighter().grounded {
            g.run(0, 1);
        }
        g.run(dir | ATTACK, 1);
        assert_eq!(g.name().as_deref(), Some(name));
        let lag = if finishes {
            g.rules.characters[0].landing_lag_frames
        } else {
            g.mv(name).landing_lag
        };
        assert_eq!(g.until_landing(0).landing_lag, lag, "{name}");
    }
}

#[test]
fn down_and_attack_together_sweep_on_a_thin_platform() {
    let on_plank = || {
        let mut g = Game::new();
        g.rules.stage = Rules::default().stage;
        let plank = g.rules.stage.platforms[1].rect;
        let f = g.world.get_mut::<Fighter>(g.id).unwrap();
        f.position = Vec2Fx::new(plank.center.x, plank.max().y + Fx::from_ratio(1, 10));
        f.grounded = false;
        g.run(0, 60);
        assert!(g.fighter().grounded && g.fighter().ground == 1);
        g
    };
    let mut g = on_plank();
    assert!(g.run(DOWN | ATTACK, 1).grounded);
    assert_eq!(g.name().as_deref(), Some("down_attack"));
    // Down alone still drops through.
    assert!(!on_plank().run(DOWN, 1).grounded);
}

#[test]
fn a_running_jump_keeps_its_momentum_through_an_aerial() {
    let mut g = Game::new();
    g.run(RIGHT, 20);
    g.run(RIGHT | JUMP, 5);
    let f = g.run(RIGHT | ATTACK, 1);
    assert!(matches!(f.action, Action::Aerial { .. }));
    assert!(f.velocity.x > g.rules.characters[0].air_speed);
}
