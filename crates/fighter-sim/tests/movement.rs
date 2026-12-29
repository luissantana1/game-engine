//! Movement on flat ground, Melee-style (spec 007, "Melee reference"):
//! walk, dash, dash dance, run, skid, turn, teeter, jumpsquat, short hop,
//! jump momentum, air friction, fast fall, landing lag; plus push-out,
//! respawn, and determinism under rollback.

use ecs_core::world::World;
use fighter_sim::{Action, Facing, Fighter, Fx, Rules, Vec2Fx, spawn_match, step};
use rollback_net::input::{
    INPUT_ATTACK, INPUT_DOWN, INPUT_DOWN_FLICK, INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT, INPUT_WALK,
};

/// Down as a key gives it: pressed and flicked.
const DOWN: u32 = (INPUT_DOWN | INPUT_DOWN_FLICK) as u32;
/// A slow stick push: down without the flick.
const PUSH_DOWN: u32 = INPUT_DOWN as u32;
const ATTACK: u32 = INPUT_ATTACK as u32;
const JUMP: u32 = INPUT_JUMP as u32;
const LEFT: u32 = INPUT_LEFT as u32;
const RIGHT: u32 = INPUT_RIGHT as u32;
const WALK: u32 = INPUT_WALK as u32;

fn fx(n: i32) -> Fx {
    Fx::from_int(n)
}

/// A one-fighter match on the main platform alone (no pass-through
/// platforms overhead: these tests are about movement on flat ground; the
/// platforms have their own tests in `ecb.rs`).
fn one_fighter() -> (World, u64, Rules) {
    let mut rules = Rules::default();
    rules.stage.platforms.truncate(1);
    let mut world = World::new();
    let ids = spawn_match(&mut world, 1, &rules);
    (world, ids[0], rules)
}

fn fighter(world: &World, id: u64) -> Fighter {
    *world.get::<Fighter>(id).unwrap()
}

fn put_in_air(world: &mut World, id: u64, x: Fx, y: Fx) {
    let f = world.get_mut::<Fighter>(id).unwrap();
    f.position = Vec2Fx::new(x, y);
    f.velocity = Vec2Fx::ZERO;
    f.grounded = false;
}

#[test]
fn spawns_standing_on_the_stage_facing_the_centre() {
    let rules = Rules::default();
    let mut world = World::new();
    let ids = spawn_match(&mut world, 2, &rules);
    let (a, b) = (fighter(&world, ids[0]), fighter(&world, ids[1]));
    assert_eq!(a.position, Vec2Fx::new(fx(-2), Fx::ZERO));
    assert_eq!(b.position, Vec2Fx::new(fx(2), Fx::ZERO));
    assert!(a.grounded && b.grounded);
    assert_eq!((a.facing, b.facing), (Facing::Right, Facing::Left));
    assert_eq!(a.jumps_left, 2);
}

fn run(world: &mut World, id: u64, rules: &Rules, buttons: u32, frames: usize) -> Fighter {
    for _ in 0..frames {
        step(world, &[buttons], rules);
    }
    fighter(world, id)
}

/// Hold jump through the jumpsquat: a full jump. Returns the fighter on
/// its liftoff frame.
fn full_jump(world: &mut World, id: u64, rules: &Rules, extra: u32) -> Fighter {
    let f = run(
        world,
        id,
        rules,
        JUMP | extra,
        rules.characters[0].jumpsquat_frames as usize + 1,
    );
    assert!(!f.grounded && f.action == Action::Jump);
    f
}

/// Step until grounded, then through the landing lag.
fn land_and_settle(world: &mut World, id: u64, rules: &Rules) {
    let mut n = 0;
    while !fighter(world, id).grounded {
        step(world, &[0], rules);
        n += 1;
        assert!(n < 300, "never landed");
    }
    run(
        world,
        id,
        rules,
        0,
        rules.characters[0].landing_lag_frames as usize,
    );
    assert_eq!(fighter(world, id).action, Action::Idle);
}

/// Run right at full speed (dash, then run).
fn get_running(world: &mut World, id: u64, rules: &Rules) -> Fighter {
    let f = run(
        world,
        id,
        rules,
        RIGHT,
        rules.characters[0].dash_frames as usize + 4,
    );
    assert_eq!(f.action, Action::Run);
    assert_eq!(f.velocity.x, rules.characters[0].run_speed);
    f
}

/// What a fighter does on the first free frame after landing, with
/// `inputs[n]` held on frame n of the lag (the last one goes on).
fn after_landing(inputs: &[u32]) -> Fighter {
    let (mut world, id, rules) = one_fighter();
    put_in_air(&mut world, id, Fx::ZERO, fx(1));
    while !fighter(&world, id).grounded {
        step(&mut world, &[0], &rules);
    }
    let lag = rules.characters[0].landing_lag_frames as usize;
    for n in 0..lag {
        assert_eq!(fighter(&world, id).action, Action::Landing, "frame {n}");
        step(&mut world, &[inputs[n.min(inputs.len() - 1)]], &rules);
    }
    fighter(&world, id)
}

#[test]
fn presses_during_landing_lag_act_on_the_first_free_frame() {
    let is_attack = |a: Action| matches!(a, Action::Attack { .. });
    assert_eq!(after_landing(&[0]).action, Action::Idle);
    // Tapped on any frame of the lag, also when let go again.
    assert_eq!(after_landing(&[JUMP, 0]).action, Action::JumpSquat);
    assert_eq!(after_landing(&[0, 0, JUMP, 0]).action, Action::JumpSquat);
    assert_eq!(after_landing(&[0, 0, 0, JUMP]).action, Action::JumpSquat);
    assert!(is_attack(after_landing(&[ATTACK, 0]).action));
    // The newest press wins.
    assert_eq!(after_landing(&[ATTACK, JUMP, 0]).action, Action::JumpSquat);
    assert!(is_attack(after_landing(&[JUMP, ATTACK, 0]).action));
    // A direction pressed and held dashes; let go again, it does nothing.
    let f = after_landing(&[0, LEFT]);
    assert_eq!((f.action, f.facing), (Action::Dash, Facing::Left));
    assert_eq!(after_landing(&[LEFT, 0]).action, Action::Idle);
    assert_eq!(after_landing(&[0, LEFT | WALK]).action, Action::Walk);
}

#[test]
fn a_landing_press_is_used_only_once() {
    let (mut world, id, rules) = one_fighter();
    put_in_air(&mut world, id, Fx::ZERO, fx(1));
    while !fighter(&world, id).grounded {
        step(&mut world, &[0], &rules);
    }
    run(&mut world, id, &rules, JUMP, 1);
    let f = run(&mut world, id, &rules, 0, 10);
    assert!(!f.grounded, "jumped");
    land_and_settle(&mut world, id, &rules);
}

#[test]
fn falls_and_lands_on_the_platform_with_landing_lag() {
    let (mut world, id, rules) = one_fighter();
    put_in_air(&mut world, id, Fx::ZERO, fx(3));
    let mut frames = 0;
    while !fighter(&world, id).grounded {
        step(&mut world, &[0], &rules);
        frames += 1;
        assert!(frames < 120, "never landed");
    }
    let f = fighter(&world, id);
    assert_eq!(f.position.y, Fx::ZERO, "lands exactly on top");
    assert_eq!(f.velocity.y, Fx::ZERO);
    assert_eq!(f.jumps_left, 2, "landing refills jumps");
    assert_eq!(f.action, Action::Landing);
    // 3 m: 15 frames speeding up to 0.12/frame (0.9 m), then ~18 more.
    assert!((31..=35).contains(&frames), "{frames} frames to land");

    // Nothing comes out during landing lag; the first free frame acts.
    let lag = rules.characters[0].landing_lag_frames as usize;
    let f = run(&mut world, id, &rules, 0, lag - 1);
    assert_eq!(f.action, Action::Landing);
    step(&mut world, &[JUMP], &rules);
    assert_eq!(fighter(&world, id).action, Action::JumpSquat);
    let f = run(&mut world, id, &rules, 0, 40);
    assert_eq!(f.position.y, Fx::ZERO, "a short hop, landed again");
}

#[test]
fn fall_speed_is_capped() {
    let (mut world, id, rules) = one_fighter();
    put_in_air(&mut world, id, fx(8), fx(8)); // off the stage's side
    let f = run(&mut world, id, &rules, 0, 60);
    assert!(!f.grounded);
    assert_eq!(f.velocity.y, -rules.characters[0].max_fall_speed);
    let c = &rules.characters[0];
    let ratio = c.max_fall_speed / c.jump_velocity;
    assert!(
        ratio > Fx::from_ratio(7, 10) && ratio < Fx::from_ratio(8, 10),
        "fall ≈ 0.75 × jump speed, as in Melee"
    );
}

#[test]
fn jumpsquat_then_full_jump_or_short_hop() {
    let c = Rules::default().characters.remove(0);
    // Held through the jumpsquat: full jump.
    let (mut world, id, rules) = one_fighter();
    for frame in 0..c.jumpsquat_frames {
        step(&mut world, &[JUMP], &rules);
        let f = fighter(&world, id);
        assert!(f.grounded && f.action == Action::JumpSquat, "frame {frame}");
    }
    step(&mut world, &[JUMP], &rules);
    let f = fighter(&world, id);
    assert!(!f.grounded);
    assert_eq!(f.velocity.y, c.jump_velocity);
    assert_eq!(f.jumps_left, 1);

    // Released during it: short hop.
    let (mut world, id, rules) = one_fighter();
    step(&mut world, &[JUMP], &rules);
    let f = run(&mut world, id, &rules, 0, c.jumpsquat_frames as usize);
    assert!(!f.grounded);
    assert_eq!(f.velocity.y, c.hop_velocity);
}

#[test]
fn jump_height_and_timing_follow_jump_velocity_and_gravity() {
    let (mut world, id, rules) = one_fighter();
    let squat = rules.characters[0].jumpsquat_frames as usize;
    let mut inputs = vec![JUMP; squat + 1];
    inputs.extend([0; 80]);
    let mut apex = Fx::ZERO;
    let mut apex_frame = 0;
    let mut landed_frame = None;
    for (frame, b) in inputs.iter().enumerate() {
        step(&mut world, &[*b], &rules);
        let f = fighter(&world, id);
        if f.position.y > apex {
            apex = f.position.y;
            apex_frame = frame;
        }
        if frame > squat && f.grounded && landed_frame.is_none() {
            landed_frame = Some(frame);
        }
    }
    // The liftoff frame moves by the jump speed; each later frame k rises
    // v - k·g while that is positive. Raw units, as the simulation does.
    let (v, g) = (
        rules.characters[0].jump_velocity.raw(),
        rules.characters[0].gravity.raw(),
    );
    let rising_frames = (1..).take_while(|k| v - k * g > 0).count() as i32;
    let expected: i32 = v + (1..=rising_frames).map(|k| v - k * g).sum::<i32>();
    assert_eq!(apex, Fx::from_raw(expected));
    assert_eq!(rising_frames, 20, "apex 20 frames after liftoff");
    assert_eq!(apex_frame, squat + 20);
    assert!(
        apex > Fx::from_ratio(16, 10) && apex < Fx::from_ratio(18, 10),
        "about 1.7 m"
    );
    let landed = landed_frame.expect("landed") - squat;
    assert!(
        (40..=44).contains(&landed),
        "landed {landed} frames after liftoff"
    );
}

#[test]
fn exactly_one_double_jump_and_it_replaces_momentum() {
    let (mut world, id, rules) = one_fighter();
    let c = &rules.characters[0];
    get_running(&mut world, id, &rules);
    full_jump(&mut world, id, &rules, RIGHT);
    run(&mut world, id, &rules, RIGHT, 5);
    assert!(fighter(&world, id).velocity.x > c.air_speed, "running jump");

    step(&mut world, &[JUMP | LEFT], &rules);
    let f = fighter(&world, id);
    assert_eq!(f.jumps_left, 0);
    assert_eq!(f.velocity.y, c.double_jump_velocity - c.gravity);
    assert_eq!(
        f.velocity.x,
        (-(c.double_jump_speed + c.air_accel)).max(-c.air_speed),
        "momentum replaced by the held direction (then one frame of drift)"
    );
    let f = run(&mut world, id, &rules, 0, 5);
    let before = f.velocity.y;
    step(&mut world, &[JUMP], &rules);
    assert_eq!(
        fighter(&world, id).velocity.y,
        before - c.gravity,
        "a third jump does nothing"
    );
}

#[test]
fn holding_jump_does_not_jump_again() {
    let (mut world, id, rules) = one_fighter();
    let mut jumps_seen = 0;
    let mut was_grounded = true;
    for _ in 0..200 {
        step(&mut world, &[JUMP], &rules);
        let f = fighter(&world, id);
        if was_grounded && !f.grounded {
            jumps_seen += 1;
        }
        was_grounded = f.grounded;
    }
    assert_eq!(jumps_seen, 1);
    let f = fighter(&world, id);
    assert!(f.grounded, "landed and stayed down while jump is held");
    assert_eq!(f.jumps_left, 2, "the held button didn't use the air jump");
}

#[test]
fn dash_then_run() {
    let (mut world, id, rules) = one_fighter();
    let c = &rules.characters[0];
    step(&mut world, &[RIGHT], &rules);
    let f = fighter(&world, id);
    assert_eq!(f.action, Action::Dash);
    assert_eq!(f.velocity.x, c.dash_speed, "dash speed at once");
    assert_eq!(f.facing, Facing::Right);
    let f = run(&mut world, id, &rules, RIGHT, c.dash_frames as usize - 1);
    assert_eq!(f.action, Action::Dash);
    assert_eq!(f.velocity.x, c.run_speed, "accelerated to run speed");
    step(&mut world, &[RIGHT], &rules);
    assert_eq!(fighter(&world, id).action, Action::Run);
}

#[test]
fn dash_dance_reverses_at_any_point_of_the_dash() {
    let c = Rules::default().characters.remove(0);
    for at in 1..c.dash_frames as usize {
        let (mut world, id, rules) = one_fighter();
        run(&mut world, id, &rules, RIGHT, at);
        step(&mut world, &[LEFT], &rules);
        let f = fighter(&world, id);
        assert_eq!((f.action, f.action_frame), (Action::Dash, 0), "after {at}");
        assert_eq!(f.facing, Facing::Left);
        assert_eq!(f.velocity.x, -c.dash_speed);
    }
}

/// Alternate right and left, `hold` frames each, with `overlap` frames of
/// both keys held while rolling from one to the other; returns every
/// action seen.
fn dash_dance(hold: usize, overlap: usize) -> Vec<Action> {
    let (mut world, id, rules) = one_fighter();
    let mut seen = vec![];
    for i in 0..10 {
        let (now, before) = if i % 2 == 0 {
            (RIGHT, LEFT)
        } else {
            (LEFT, RIGHT)
        };
        let mut inputs = vec![now | before; if i > 0 { overlap } else { 0 }];
        inputs.extend(vec![now; hold]);
        for b in inputs {
            step(&mut world, &[b], &rules);
            seen.push(fighter(&world, id).action);
        }
    }
    seen
}

#[test]
fn a_dash_dance_at_any_human_tempo_never_skids() {
    let dash = Rules::default().characters[0].dash_frames as usize;
    for hold in 1..=dash {
        // The overlap frames already count toward the new dash.
        for overlap in [0, 1, 3].into_iter().filter(|o| hold + o <= dash) {
            let seen = dash_dance(hold, overlap);
            assert!(
                seen.iter().all(|a| *a == Action::Dash),
                "hold {hold}, overlap {overlap}: {seen:?}"
            );
        }
    }
    // Holding a direction past the dash runs; reversing then is a skid.
    let seen = dash_dance(dash + 10, 0);
    assert!(seen.contains(&Action::Run) && seen.contains(&Action::RunTurn));
}

#[test]
fn both_directions_held_roll_to_the_newest_then_go_neutral() {
    let roll = fighter_sim::movement::KEY_ROLL_FRAMES as usize;
    let (mut world, id, rules) = one_fighter();
    get_running(&mut world, id, &rules);
    // Rolling onto left while right is still held turns, not brakes.
    step(&mut world, &[RIGHT | LEFT], &rules);
    assert_eq!(fighter(&world, id).action, Action::RunTurn);

    // Standing: a short overlap follows the newest key...
    let (mut world, id, rules) = one_fighter();
    step(&mut world, &[LEFT], &rules);
    let f = run(&mut world, id, &rules, LEFT | RIGHT, roll);
    assert_eq!((f.action, f.facing), (Action::Dash, Facing::Right));
    assert_eq!(f.last_dir, 1);
    // ...and holding both any longer is neutral.
    step(&mut world, &[LEFT | RIGHT], &rules);
    assert_eq!(fighter(&world, id).last_dir, 0, "neutral");
    let f = run(&mut world, id, &rules, LEFT | RIGHT, 40);
    assert_eq!(f.action, Action::Idle, "the dash ended and he stands");
    assert_eq!(f.velocity.x, Fx::ZERO);
    // Letting go of one key: the other one counts again.
    step(&mut world, &[LEFT], &rules);
    assert_eq!(fighter(&world, id).facing, Facing::Left);
}

#[test]
fn both_directions_held_in_the_air_is_neutral_drift() {
    let (mut world, id, rules) = one_fighter();
    let c = &rules.characters[0];
    put_in_air(&mut world, id, Fx::ZERO, fx(5));
    run(&mut world, id, &rules, RIGHT, 20);
    let f = run(&mut world, id, &rules, LEFT | RIGHT, 10);
    // Left joins right: 3 roll frames steer left (the newest key), then
    // neutral, where air friction slows the drift.
    assert!(f.velocity.x < c.air_speed, "slowing: no direction");
}

#[test]
fn letting_go_of_a_run_skids_to_a_stop() {
    let (mut world, id, rules) = one_fighter();
    let c = &rules.characters[0];
    get_running(&mut world, id, &rules);
    step(&mut world, &[0], &rules);
    let f = fighter(&world, id);
    assert_eq!(f.action, Action::RunBrake);
    assert_eq!(f.velocity.x, c.run_speed - c.traction, "slowed by traction");
    let f = run(&mut world, id, &rules, 0, c.run_brake_frames as usize);
    assert_eq!(f.action, Action::Idle);
    assert!(f.velocity.x > Fx::ZERO, "still sliding");
    let f = run(&mut world, id, &rules, 0, 30);
    assert_eq!(f.velocity.x, Fx::ZERO);
}

#[test]
fn turning_from_a_run_skids_then_runs_back() {
    let (mut world, id, rules) = one_fighter();
    let c = &rules.characters[0];
    get_running(&mut world, id, &rules);
    step(&mut world, &[LEFT], &rules);
    assert_eq!(fighter(&world, id).action, Action::RunTurn);
    assert_eq!(
        fighter(&world, id).facing,
        Facing::Right,
        "turns at the end"
    );
    let f = run(&mut world, id, &rules, LEFT, c.run_turn_frames as usize);
    assert_eq!(f.action, Action::Run);
    assert_eq!(f.facing, Facing::Left);
    let f = run(&mut world, id, &rules, LEFT, 30);
    assert_eq!(f.velocity.x, -c.run_speed);
}

#[test]
fn a_turn_out_of_a_brake_continues_the_same_skid() {
    let (mut world, id, rules) = one_fighter();
    let c = &rules.characters[0];
    get_running(&mut world, id, &rules);
    let f = run(&mut world, id, &rules, 0, 5); // braking
    assert_eq!((f.action, f.action_frame), (Action::RunBrake, 4));
    step(&mut world, &[LEFT], &rules);
    let f = fighter(&world, id);
    assert_eq!(f.action, Action::RunTurn);
    assert_eq!(f.action_frame, 5, "the skid's frames carry on");

    // Flip-flopping during the skid never starts it over: the frame count
    // only grows until the skid is done, and it ends within one turn.
    let mut last = f.action_frame;
    let mut frames = 0;
    while matches!(
        fighter(&world, id).action,
        Action::RunBrake | Action::RunTurn
    ) {
        let b = if frames % 4 < 2 { RIGHT } else { LEFT };
        step(&mut world, &[b], &rules);
        let f = fighter(&world, id);
        if matches!(f.action, Action::RunBrake | Action::RunTurn) {
            assert!(f.action_frame > last, "skid restarted: {f:?}");
            last = f.action_frame;
        }
        frames += 1;
        assert!(frames <= c.run_turn_frames as usize, "skid never ended");
    }
}

#[test]
fn landing_with_a_direction_held_walks_and_a_new_press_dashes() {
    let (mut world, id, rules) = one_fighter();
    let c = &rules.characters[0];
    full_jump(&mut world, id, &rules, RIGHT);
    let mut n = 0;
    while matches!(
        fighter(&world, id).action,
        Action::Jump | Action::Fall | Action::Landing
    ) {
        step(&mut world, &[RIGHT], &rules);
        n += 1;
        assert!(n < 100);
    }
    let f = fighter(&world, id);
    assert_eq!(f.action, Action::Walk, "on the first free frame");
    let f = run(&mut world, id, &rules, RIGHT, 40);
    assert_eq!(f.action, Action::Walk, "held from the air: walks");
    assert_eq!(f.velocity.x, c.walk_speed, "building to full walk speed");
    step(&mut world, &[0], &rules);
    step(&mut world, &[RIGHT], &rules);
    assert_eq!(
        fighter(&world, id).action,
        Action::Dash,
        "pressed again: dash"
    );
}

#[test]
fn walking_accelerates_turns_and_slides_to_a_stop() {
    let (mut world, id, rules) = one_fighter();
    let c = &rules.characters[0];
    step(&mut world, &[RIGHT | WALK], &rules);
    let f = fighter(&world, id);
    assert_eq!(f.action, Action::Walk);
    assert_eq!(f.velocity.x, c.walk_start_speed + c.walk_accel, "a creep");
    let f = run(&mut world, id, &rules, RIGHT | WALK, 10);
    assert!(f.velocity.x > c.walk_start_speed && f.velocity.x < c.walk_speed);
    let f = run(&mut world, id, &rules, RIGHT | WALK, 25);
    assert_eq!(f.velocity.x, c.walk_speed, "full walk after ~0.5 s");
    step(&mut world, &[LEFT | WALK], &rules);
    let f = fighter(&world, id);
    assert_eq!(f.facing, Facing::Left, "walking turns at once");
    step(&mut world, &[WALK], &rules);
    assert_eq!(
        fighter(&world, id).action,
        Action::Idle,
        "modifier alone stands"
    );
    let f = run(&mut world, id, &rules, 0, 20);
    assert_eq!(f.velocity.x, Fx::ZERO);
    assert!(c.walk_speed < c.dash_speed && c.dash_speed < c.run_speed);
}

#[test]
fn running_off_the_edge_falls_with_one_jump_left() {
    let (mut world, id, rules) = one_fighter();
    let mut left_ground_at = None;
    for frame in 0..200 {
        step(&mut world, &[RIGHT], &rules);
        if left_ground_at.is_none() && !fighter(&world, id).grounded {
            left_ground_at = Some(frame);
            let f = fighter(&world, id);
            assert_eq!(f.jumps_left, 1);
            assert_eq!(f.action, Action::Fall);
            assert!(
                f.velocity.x <= rules.characters[0].air_speed,
                "clamped on entering fall"
            );
        }
    }
    let frame = left_ground_at.expect("ran off");
    // From x = -2: a dash, then 0.07/frame; the position passes x = 4
    // after about 86 frames.
    assert!(
        (84..=88).contains(&frame),
        "left the ground on frame {frame}"
    );
    assert_eq!(fighter(&world, id).facing, Facing::Right);
}

#[test]
fn walking_stops_at_the_edge_and_teeters() {
    let (mut world, id, rules) = one_fighter();
    let f = run(&mut world, id, &rules, RIGHT | WALK, 400);
    assert!(f.grounded);
    assert_eq!(f.action, Action::Teeter);
    assert_eq!(f.position.x, fx(4), "on the very edge");
    assert_eq!(f.velocity.x, Fx::ZERO);
    let f = run(&mut world, id, &rules, 0, 10);
    assert_eq!(f.action, Action::Teeter, "keeps teetering");
    // Dashing goes off.
    let f = run(&mut world, id, &rules, RIGHT, 3);
    assert!(!f.grounded, "a dash goes off the edge");
}

#[test]
fn facing_changes_on_the_ground_but_not_in_the_air() {
    let (mut world, id, rules) = one_fighter();
    step(&mut world, &[LEFT], &rules);
    assert_eq!(fighter(&world, id).facing, Facing::Left);
    full_jump(&mut world, id, &rules, 0);
    // The dash's momentum carries left at first; steering turns it.
    let f = run(&mut world, id, &rules, RIGHT, 15);
    assert!(!f.grounded);
    assert_eq!(f.facing, Facing::Left, "no turning in the air");
    assert!(f.velocity.x > Fx::ZERO, "but air control steers right");
    assert!(f.velocity.x <= rules.characters[0].air_speed);
}

#[test]
fn jumping_carries_ground_speed_until_the_jump_ends() {
    let (mut world, id, rules) = one_fighter();
    let c = &rules.characters[0];
    get_running(&mut world, id, &rules);
    // The jumpsquat slides with doubled traction (above walk speed).
    step(&mut world, &[RIGHT | JUMP], &rules);
    let f = fighter(&world, id);
    assert_eq!(f.action, Action::JumpSquat);
    assert_eq!(f.velocity.x, c.run_speed - c.traction * 2);

    let f = run(
        &mut world,
        id,
        &rules,
        RIGHT | JUMP,
        c.jumpsquat_frames as usize - 1,
    );
    assert_eq!(f.action, Action::JumpSquat);
    let slid = f.velocity.x;
    step(&mut world, &[RIGHT | JUMP], &rules);
    let f = fighter(&world, id);
    assert_eq!(f.action, Action::Jump);
    assert_eq!(
        f.velocity.x,
        (slid * c.jump_carry + c.jump_boost).min(c.jump_max_speed),
        "carried share of ground speed + boost, capped"
    );
    assert!(f.velocity.x > c.air_speed);
    // Rising and holding forward: above air speed, air friction slows it.
    step(&mut world, &[RIGHT], &rules);
    assert_eq!(
        fighter(&world, id).velocity.x,
        c.jump_max_speed - c.air_friction
    );
    // The extra speed lasts the whole jump state (past the apex)...
    let f = run(&mut world, id, &rules, RIGHT, c.jump_frames as usize - 2);
    assert_eq!(f.action, Action::Jump);
    assert!(f.velocity.y < Fx::ZERO, "already falling");
    assert!(f.velocity.x > c.air_speed, "still faster than air speed");
    // ...then the jump becomes a fall, clamped to air speed.
    step(&mut world, &[RIGHT], &rules);
    let f = fighter(&world, id);
    assert!(!f.grounded);
    assert_eq!(f.action, Action::Fall);
    assert_eq!(f.velocity.x, c.air_speed);
}

#[test]
fn running_jumps_go_further_than_standing_ones() {
    let distance = |before: u32, frames: usize| {
        let (mut world, id, mut rules) = one_fighter();
        rules.stage.platforms[0].rect.half.x = fx(40);
        run(&mut world, id, &rules, before, frames);
        let x0 = fighter(&world, id).position.x;
        full_jump(&mut world, id, &rules, RIGHT);
        let mut n = 0;
        while !fighter(&world, id).grounded {
            step(&mut world, &[RIGHT], &rules);
            n += 1;
            assert!(n < 100);
        }
        (fighter(&world, id).position.x - x0).to_f32()
    };
    let stand = distance(0, 1);
    let walk = distance(RIGHT | WALK, 40);
    let running = distance(RIGHT, 40);
    assert!(stand < walk && walk < running, "{stand} {walk} {running}");
    assert!(running > stand * 1.4, "{running} vs {stand}");
}

#[test]
fn air_drift_reaches_top_speed_and_air_friction_slows_it() {
    let (mut world, id, rules) = one_fighter();
    let c = &rules.characters[0];
    put_in_air(&mut world, id, Fx::ZERO, fx(5));
    let f = run(&mut world, id, &rules, RIGHT, 20);
    assert_eq!(f.velocity.x, c.air_speed);
    step(&mut world, &[0], &rules);
    assert_eq!(
        fighter(&world, id).velocity.x,
        c.air_speed - c.air_friction,
        "no input: air friction"
    );
}

#[test]
fn a_slow_stick_push_does_not_fast_fall() {
    let (mut world, id, rules) = one_fighter();
    full_jump(&mut world, id, &rules, 0);
    run(&mut world, id, &rules, 0, 25); // past the apex
    let f = run(&mut world, id, &rules, PUSH_DOWN, 5);
    assert!(!f.fast_falling, "down without a flick");
    // Flicking while the stick is already down: the flick bit's press.
    step(&mut world, &[DOWN], &rules);
    assert!(fighter(&world, id).fast_falling);
}

/// Frames from liftoff until the fighter is falling (vy < 0 at the start
/// of a frame), with no input.
fn frames_to_first_fall(rules: &Rules) -> usize {
    let (mut world, id, _) = one_fighter();
    full_jump(&mut world, id, rules, 0);
    let mut n = 0;
    while fighter(&world, id).velocity.y >= Fx::ZERO {
        step(&mut world, &[0], rules);
        n += 1;
    }
    n
}

/// Flick down `early` frames before the first falling frame and hold it;
/// returns whether the fighter fast falls on that first falling frame.
fn early_flick_fast_falls(early: usize) -> bool {
    let (mut world, id, rules) = one_fighter();
    let rising = frames_to_first_fall(&rules);
    full_jump(&mut world, id, &rules, 0);
    run(&mut world, id, &rules, 0, rising - early);
    run(&mut world, id, &rules, DOWN, early + 1).fast_falling
}

#[test]
fn a_held_flick_just_before_the_top_still_fast_falls() {
    let window = Rules::default().characters[0].fast_fall_flick_frames as usize;
    // Flicked on the falling frame itself (0) up to window - 1 frames
    // before: fast fall on the first falling frame, as in Melee.
    for early in 0..window {
        assert!(early_flick_fast_falls(early), "{early} frames early");
    }
    assert!(!early_flick_fast_falls(window), "too early");

    // Flicked early but let go: nothing.
    let (mut world, id, rules) = one_fighter();
    let rising = frames_to_first_fall(&rules);
    full_jump(&mut world, id, &rules, 0);
    run(&mut world, id, &rules, 0, rising - 2);
    step(&mut world, &[DOWN], &rules);
    let f = run(&mut world, id, &rules, 0, 3);
    assert!(!f.fast_falling, "released before the top");

    // Down held from the jumpsquat: the jump uses it up.
    let (mut world, id, rules) = one_fighter();
    full_jump(&mut world, id, &rules, DOWN);
    let f = run(&mut world, id, &rules, DOWN, 40);
    assert!(!f.fast_falling, "held since the ground");
}

#[test]
fn fast_fall_only_after_the_apex() {
    let (mut world, id, rules) = one_fighter();
    let c = &rules.characters[0];
    full_jump(&mut world, id, &rules, 0);
    step(&mut world, &[DOWN], &rules);
    let f = fighter(&world, id);
    assert!(
        !f.fast_falling && f.velocity.y > Fx::ZERO,
        "rising: no effect"
    );
    run(&mut world, id, &rules, 0, 25); // past the apex
    step(&mut world, &[DOWN], &rules);
    let f = fighter(&world, id);
    assert!(f.fast_falling);
    assert_eq!(f.velocity.y, -c.fast_fall_speed);
    let f = run(&mut world, id, &rules, 0, 3);
    assert_eq!(f.velocity.y, -c.fast_fall_speed, "stays fast");
    assert!(f.fast_falling);
    step(&mut world, &[JUMP], &rules);
    let f = fighter(&world, id);
    assert!(!f.fast_falling, "an air jump ends it");
    land_and_settle(&mut world, id, &rules);
    assert!(!fighter(&world, id).fast_falling);
}

#[test]
fn pushed_out_of_the_platform_side() {
    let (mut world, id, rules) = one_fighter();
    // The ECB's left point (x − 0.2) at x = 4.1 is 0.1 m inside the
    // platform's side wall (x ≤ 4), at y ≈ −0.45.
    put_in_air(&mut world, id, Fx::from_ratio(41, 10), -Fx::ONE);
    step(&mut world, &[0], &rules);
    let f = fighter(&world, id);
    assert_eq!(f.position.x, Fx::from_ratio(42, 10));
    assert_eq!(f.velocity.x, Fx::ZERO);
    assert!(!f.grounded);
}

#[test]
fn leaving_the_blast_zone_respawns() {
    let (mut world, id, rules) = one_fighter();
    put_in_air(&mut world, id, fx(6), fx(0));
    let mut respawned = false;
    for _ in 0..200 {
        step(&mut world, &[0], &rules);
        let f = fighter(&world, id);
        if f.grounded && f.position == rules.stage.spawns[0] && f.action == Action::Idle {
            respawned = true;
            break;
        }
    }
    assert!(respawned, "fell below y = -6 and came back to its spawn");
}

/// A fixed pseudo-random input sequence for `players`.
fn random_inputs(seed: u32, frames: usize, players: usize) -> Vec<Vec<u32>> {
    let mut s = seed;
    (0..frames)
        .map(|_| {
            (0..players)
                .map(|_| {
                    s ^= s << 13;
                    s ^= s >> 17;
                    s ^= s << 5;
                    s & 0xff // every input bit
                })
                .collect()
        })
        .collect()
}

fn checksum(world: &World) -> u64 {
    let mut registry = rollback_net::registry::RollbackRegistry::new();
    fighter_sim::register(&mut registry);
    world.checksum(&registry.world_checksum_fn())
}

#[test]
fn same_inputs_give_identical_checksums() {
    let mut rules = Rules::default();
    rules.flow.countdown_frames = 0;
    let inputs = random_inputs(7, 600, 4);
    let run = || {
        let mut world = World::new();
        spawn_match(&mut world, 4, &rules);
        inputs
            .iter()
            .map(|b| {
                step(&mut world, b, &rules);
                checksum(&world)
            })
            .collect::<Vec<_>>()
    };
    let (a, b) = (run(), run());
    assert_eq!(a, b);
    // The fighters actually moved: the checksum isn't stuck.
    assert!(a.windows(2).filter(|w| w[0] != w[1]).count() > 500);
}

#[test]
fn rollback_resimulation_matches() {
    // Sync test with interval 1: every frame is simulated, rolled back to
    // its snapshot, simulated again, and the checksums compared.
    use rollback_net::schedule::RollbackSchedule;
    use rollback_net::{DesyncDetection, FrameInputs, PlayerInput, SessionBuilder};

    let mut rules = Rules::default();
    rules.flow.countdown_frames = 0;
    let mut schedule = RollbackSchedule::new();
    fighter_sim::add_systems(&mut schedule, rules.clone());
    let mut session = SessionBuilder::new()
        .with_num_players(2)
        .with_desync_detection(DesyncDetection::On { interval: 1 })
        .with_schedule(schedule)
        .start_synctest_session();
    fighter_sim::register(session.registry_mut());
    spawn_match(session.world_mut(), 2, &rules);

    for (frame, b) in random_inputs(42, 600, 2).iter().enumerate() {
        let input = |buttons| PlayerInput {
            buttons,
            ..Default::default()
        };
        let result = session.advance_frame(&FrameInputs {
            frame: frame as u64,
            local: input(b[0]),
            remote: vec![(1, input(b[1]))],
        });
        assert!(!result.desync_detected, "desync on frame {frame}");
    }
    let frames = session
        .world()
        .query::<fighter_sim::MatchState>()
        .next()
        .unwrap()
        .1
        .frame;
    assert_eq!(frames, 600);
}
