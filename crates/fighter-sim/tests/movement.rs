//! Phase B behaviour: falling, landing, jumping, walking off, push-out,
//! respawn, and determinism under rollback.

use ecs_core::world::World;
use fighter_sim::{Facing, Fighter, Fx, Rules, Vec2Fx, spawn_match, step};
use rollback_net::input::{INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT};

const JUMP: u32 = INPUT_JUMP as u32;
const LEFT: u32 = INPUT_LEFT as u32;
const RIGHT: u32 = INPUT_RIGHT as u32;

fn fx(n: i32) -> Fx {
    Fx::from_int(n)
}

/// A one-fighter match; returns the world and the fighter entity.
fn one_fighter() -> (World, u64, Rules) {
    let rules = Rules::default();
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

#[test]
fn falls_and_lands_on_the_platform() {
    let (mut world, id, _) = one_fighter();
    let rules = Rules::default();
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
    // 3 m under 0.008/frame² gravity: about 27 frames.
    assert!((25..=30).contains(&frames), "{frames} frames to land");
    // And stays there.
    for _ in 0..30 {
        step(&mut world, &[0], &rules);
    }
    assert_eq!(fighter(&world, id).position.y, Fx::ZERO);
}

#[test]
fn fall_speed_is_capped() {
    let (mut world, id, rules) = one_fighter();
    put_in_air(&mut world, id, fx(8), fx(8)); // off the stage's side
    for _ in 0..60 {
        step(&mut world, &[0], &rules);
    }
    let f = fighter(&world, id);
    assert!(!f.grounded);
    assert_eq!(f.velocity.y, -rules.character.max_fall_speed);
}

#[test]
fn jump_height_and_timing_follow_jump_velocity_and_gravity() {
    let (mut world, id, rules) = one_fighter();
    let mut inputs = vec![JUMP];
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
        if frame > 0 && f.grounded && landed_frame.is_none() {
            landed_frame = Some(frame);
        }
    }
    // Gravity is applied before moving, so frame k rises v - k·g while that
    // is positive. Computed in raw units, exactly as the simulation does:
    // 0.16 and 0.008 are not exact in Q16.16 (10485 and 524 raw).
    let (v, g) = (
        rules.character.jump_velocity.raw(),
        rules.character.gravity.raw(),
    );
    let rising_frames = (1..).take_while(|k| v - k * g > 0).count() as i32;
    let expected: i32 = (1..=rising_frames).map(|k| v - k * g).sum();
    assert_eq!(apex, Fx::from_raw(expected));
    assert_eq!(rising_frames, 20, "apex after 20 frames (1/3 s)");
    assert_eq!(apex_frame, 19);
    assert!(
        apex > Fx::from_ratio(3, 2) && apex < Fx::from_ratio(16, 10),
        "about 1.5 m"
    );
    let landed = landed_frame.expect("landed");
    assert!((37..=40).contains(&landed), "landed on frame {landed}");
}

#[test]
fn exactly_one_double_jump() {
    let (mut world, id, rules) = one_fighter();
    step(&mut world, &[JUMP], &rules);
    assert_eq!(fighter(&world, id).jumps_left, 1);
    for _ in 0..5 {
        step(&mut world, &[0], &rules);
    }
    step(&mut world, &[JUMP], &rules);
    let f = fighter(&world, id);
    assert_eq!(f.jumps_left, 0);
    assert_eq!(
        f.velocity.y,
        rules.character.double_jump_velocity - rules.character.gravity
    );
    for _ in 0..5 {
        step(&mut world, &[0], &rules);
    }
    let before = fighter(&world, id).velocity.y;
    step(&mut world, &[JUMP], &rules);
    assert_eq!(
        fighter(&world, id).velocity.y,
        before - rules.character.gravity,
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
fn walking_off_the_edge_falls_with_one_jump_left() {
    let (mut world, id, rules) = one_fighter();
    let mut left_ground_at = None;
    for frame in 0..200 {
        step(&mut world, &[RIGHT], &rules);
        if left_ground_at.is_none() && !fighter(&world, id).grounded {
            left_ground_at = Some(frame);
            assert_eq!(fighter(&world, id).jumps_left, 1);
        }
    }
    let frame = left_ground_at.expect("walked off");
    // From x = -2 at 0.05/frame, the body (±0.2) clears x = 4 after 6.2 m.
    assert!(
        (123..=126).contains(&frame),
        "left the ground on frame {frame}"
    );
    assert_eq!(fighter(&world, id).facing, Facing::Right);
}

#[test]
fn walking_sets_facing_but_air_input_does_not() {
    let (mut world, id, rules) = one_fighter();
    step(&mut world, &[LEFT], &rules);
    assert_eq!(fighter(&world, id).facing, Facing::Left);
    assert_eq!(fighter(&world, id).velocity.x, -rules.character.walk_speed);
    step(&mut world, &[JUMP], &rules);
    for _ in 0..5 {
        step(&mut world, &[RIGHT], &rules);
    }
    let f = fighter(&world, id);
    assert!(!f.grounded);
    assert_eq!(f.facing, Facing::Left, "no turning in the air");
    assert!(f.velocity.x > Fx::ZERO, "but air control steers right");
    assert!(f.velocity.x <= rules.character.air_speed);
}

#[test]
fn air_control_reaches_top_speed_and_keeps_momentum() {
    let (mut world, id, rules) = one_fighter();
    put_in_air(&mut world, id, Fx::ZERO, fx(5));
    for _ in 0..20 {
        step(&mut world, &[RIGHT], &rules);
    }
    assert_eq!(fighter(&world, id).velocity.x, rules.character.air_speed);
    step(&mut world, &[0], &rules);
    assert_eq!(
        fighter(&world, id).velocity.x,
        rules.character.air_speed,
        "no input keeps momentum"
    );
}

#[test]
fn pushed_out_of_the_platform_side() {
    let (mut world, id, rules) = one_fighter();
    // Body ±0.2 around x = 4.1 sticks 0.1 m into the platform (x ≤ 4).
    put_in_air(&mut world, id, Fx::from_ratio(41, 10), -Fx::HALF);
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
        if f.grounded && f.position == rules.stage.spawns[0] {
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
                    s & 0x3f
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
    let rules = Rules::default();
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

    let rules = Rules::default();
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
