//! The Melee-style ECB (spec 007, D11): which point touches what, swept
//! landing, ceilings, walls, edges, pass-through platforms and the drop lock.

use ecs_core::world::World;
use fighter_sim::{Action, Ecb, Fighter, Fx, PlatformKind, Rules, Vec2Fx, spawn_match, step};
use rollback_net::input::{INPUT_DOWN, INPUT_DOWN_FLICK, INPUT_JUMP, INPUT_RIGHT, INPUT_WALK};

/// Down as a key gives it: pressed and flicked.
const DOWN: u32 = (INPUT_DOWN | INPUT_DOWN_FLICK) as u32;
const JUMP: u32 = INPUT_JUMP as u32;
const RIGHT: u32 = INPUT_RIGHT as u32;
const WALK: u32 = INPUT_WALK as u32;

fn r(n: i32, d: i32) -> Fx {
    Fx::from_ratio(n, d)
}

fn setup() -> (World, u64, Rules) {
    let rules = Rules::default();
    let mut world = World::new();
    let ids = spawn_match(&mut world, 1, &rules);
    (world, ids[0], rules)
}

fn get(world: &World, id: u64) -> Fighter {
    *world.get::<Fighter>(id).unwrap()
}

fn set(world: &mut World, id: u64, edit: impl FnOnce(&mut Fighter)) {
    edit(world.get_mut::<Fighter>(id).unwrap());
}

fn put_in_air(world: &mut World, id: u64, rules: &Rules, x: Fx, y: Fx) {
    set(world, id, |f| {
        f.position = Vec2Fx::new(x, y);
        f.velocity = Vec2Fx::ZERO;
        f.grounded = false;
        f.ecb = rules.characters[0].ecb_air;
    });
}

/// Step with no input until grounded; returns the frames taken.
fn frames_to_land(world: &mut World, id: u64, rules: &Rules) -> u32 {
    let mut n = 0;
    while !get(world, id).grounded {
        step(world, &[0], rules);
        n += 1;
        assert!(n < 300, "never landed");
    }
    n
}

/// Hold jump (plus `extra`) through the jumpsquat: a full jump.
fn jump(world: &mut World, id: u64, rules: &Rules, extra: u32) {
    for _ in 0..=rules.characters[0].jumpsquat_frames {
        step(world, &[JUMP | extra], rules);
    }
    assert!(!get(world, id).grounded);
}

/// Through the landing lag after landing.
fn settle(world: &mut World, id: u64, rules: &Rules) {
    for _ in 0..rules.characters[0].landing_lag_frames {
        step(world, &[0], rules);
    }
    assert_eq!(get(world, id).action, Action::Idle);
}

#[test]
fn default_shapes_are_valid_and_grounded_bottom_is_the_position() {
    let c = fighter_sim::default_character();
    assert_eq!(c.ecb_ground.problem(), None);
    assert_eq!(c.ecb_air.problem(), None);
    assert_eq!(c.ecb_ground.bottom, Fx::ZERO, "locked to the position");
    let (world, id, rules) = setup();
    assert_eq!(get(&world, id).ecb, rules.characters[0].ecb_ground);
}

#[test]
fn leaving_the_ground_freezes_only_the_bottom_point_for_ten_frames() {
    let (mut world, id, rules) = setup();
    let c = &rules.characters[0];
    let air_but_feet = Ecb {
        bottom: Fx::ZERO,
        ..c.ecb_air
    };
    jump(&mut world, id, &rules, 0);
    for frame in 0..c.airborne_lock_frames {
        let f = get(&world, id);
        assert!(!f.grounded);
        assert_eq!(
            f.ecb, air_but_feet,
            "frame {frame}: air shape, bottom at the feet"
        );
        step(&mut world, &[0], &rules);
    }
    assert_eq!(get(&world, id).ecb, c.ecb_air, "unfrozen after 10 frames");
    frames_to_land(&mut world, id, &rules);
    assert_eq!(get(&world, id).ecb, c.ecb_ground);
}

#[test]
fn landing_snaps_the_position_onto_the_top() {
    let (mut world, id, rules) = setup();
    put_in_air(&mut world, id, &rules, Fx::ZERO, Fx::ONE);
    frames_to_land(&mut world, id, &rules);
    let f = get(&world, id);
    assert_eq!(f.position.y, Fx::ZERO);
    assert_eq!(f.velocity.y, Fx::ZERO);
    assert_eq!(f.ground, 0, "on the main platform");
}

/// The mobility rule: a lower ECB bottom touches the floor sooner. This is
/// how Melee's aerials that reach down land early.
#[test]
fn a_lower_ecb_bottom_lands_sooner() {
    // Melee's aerial interrupt: a move that brings the bottom point down
    // towards the feet (never below them) lands earlier.
    let fall = |bottom: Fx| {
        let (mut world, id, mut rules) = setup();
        rules.characters[0].ecb_air.bottom = bottom;
        put_in_air(&mut world, id, &rules, Fx::ZERO, Fx::from_int(2));
        frames_to_land(&mut world, id, &rules)
    };
    let feet = fall(Fx::ZERO);
    let tucked = fall(r(15, 100));
    let high = fall(r(3, 10));
    assert!(feet < tucked && tucked < high, "{feet} {tucked} {high}");
}

#[test]
fn landing_is_swept_so_fast_falls_never_pass_through() {
    let (mut world, id, mut rules) = setup();
    // Faster than the 0.1 m thick pass-through platforms.
    rules.characters[0].max_fall_speed = r(1, 2);
    rules.characters[0].gravity = r(1, 2);
    put_in_air(&mut world, id, &rules, Fx::ZERO, Fx::from_int(4));
    frames_to_land(&mut world, id, &rules);
    let f = get(&world, id);
    assert_eq!(f.position.y, r(27, 10), "stopped on the top platform");
    assert_eq!(f.ground, 3);
}

#[test]
fn stands_on_the_edge_until_the_bottom_point_passes_it() {
    let (mut world, id, rules) = setup();
    // Running, one step short of the edge at x = 4 (integer maths: exact).
    set(&mut world, id, |f| {
        f.position.x = Fx::from_int(4) - rules.characters[0].run_speed;
        f.velocity.x = rules.characters[0].run_speed;
        f.action = Action::Run;
        f.action_frame = 20;
    });
    step(&mut world, &[RIGHT], &rules); // exactly on the edge
    assert_eq!(get(&world, id).position.x, Fx::from_int(4));
    assert!(get(&world, id).grounded, "the edge itself still holds");
    step(&mut world, &[RIGHT], &rules); // past it
    let f = get(&world, id);
    assert!(!f.grounded);
    assert_eq!(f.jumps_left, 1, "ground jump spent");
    assert_eq!(f.ecb_lock, rules.characters[0].airborne_lock_frames - 1);
    assert_eq!(f.ecb.bottom, Fx::ZERO, "bottom frozen at the feet");
    assert_eq!(f.ecb.top, rules.characters[0].ecb_air.top);
}

#[test]
fn walking_teeters_on_the_edge_instead() {
    let (mut world, id, rules) = setup();
    set(&mut world, id, |f| {
        f.position.x = Fx::from_int(4) - r(1, 100)
    });
    for _ in 0..10 {
        step(&mut world, &[RIGHT | WALK], &rules);
    }
    let f = get(&world, id);
    assert!(f.grounded);
    assert_eq!(f.action, Action::Teeter);
    assert_eq!(f.position.x, Fx::from_int(4));
    assert_eq!(f.ecb, rules.characters[0].ecb_ground);
}

#[test]
fn side_points_stop_at_walls() {
    let (mut world, id, rules) = setup();
    // Beside the main platform (x −4..4, y −1..0), side points at about
    // y −0.05, drifting right into its left wall. Down is held (a slow
    // push, no fast fall) so it doesn't catch the ledge.
    put_in_air(&mut world, id, &rules, r(-43, 10), -r(6, 10));
    for _ in 0..10 {
        step(&mut world, &[RIGHT | INPUT_DOWN as u32], &rules);
    }
    let f = get(&world, id);
    let right_point = f.ecb.right_point(f.position);
    assert_eq!(right_point.x, -Fx::from_int(4), "right point on the wall");
    assert_eq!(f.velocity.x, Fx::ZERO);
}

#[test]
fn top_point_stops_at_ceilings() {
    let (mut world, id, rules) = setup();
    // Under the main platform (underside y = −1), jumping up into it.
    put_in_air(&mut world, id, &rules, Fx::ZERO, -Fx::from_int(3));
    set(&mut world, id, |f| f.velocity.y = r(3, 10));
    // Top point: −2 → −1.708 → −1.424 → −1.148 → would pass −1.
    for _ in 0..4 {
        step(&mut world, &[0], &rules);
    }
    let f = get(&world, id);
    assert_eq!(
        f.ecb.top_point(f.position).y,
        -Fx::ONE,
        "head on the ceiling"
    );
    assert_eq!(f.velocity.y, Fx::ZERO);
}

#[test]
fn jumps_up_through_pass_through_platforms_and_lands_on_them() {
    let (mut world, id, rules) = setup();
    assert_eq!(rules.stage.platforms[1].kind, PlatformKind::PassThrough);
    // Spawn at x = −2, under the left platform (top 1.4).
    jump(&mut world, id, &rules, 0);
    let landed = frames_to_land(&mut world, id, &rules);
    let f = get(&world, id);
    assert_eq!(f.ground, 1, "landed on the left platform");
    assert_eq!(f.position.y, r(7, 5));
    assert!(landed < 40, "on the way down, not back on the floor");
}

#[test]
fn down_drops_through_ignoring_that_platform_until_below_it() {
    let (mut world, id, rules) = setup();
    let c = &rules.characters[0];
    jump(&mut world, id, &rules, 0);
    frames_to_land(&mut world, id, &rules);
    settle(&mut world, id, &rules);
    assert_eq!(get(&world, id).ground, 1);
    let top = rules.stage.platforms[1].top();

    step(&mut world, &[DOWN], &rules);
    let f = get(&world, id);
    assert!(!f.grounded, "dropped");
    assert_eq!(f.action, Action::Fall);
    assert!(!f.fast_falling, "the drop's down press isn't a fast fall");
    assert_eq!(f.jumps_left, 1);
    assert_eq!(f.skip_platform, 2, "platform 1 ignored");
    assert_eq!(
        f.ecb.bottom,
        Fx::ZERO,
        "bottom frozen at the feet, never below"
    );
    assert_eq!(
        f.velocity.y,
        -c.drop_speed - c.gravity,
        "drop speed, then gravity"
    );
    assert!(
        f.position.y < top,
        "already under the top: would re-land if not ignored"
    );

    let mut cleared = None;
    for frame in 1..60 {
        step(&mut world, &[0], &rules);
        let f = get(&world, id);
        if f.skip_platform == 0 && cleared.is_none() {
            cleared = Some(frame);
            assert!(f.ecb.bottom_point(f.position).y < rules.stage.platforms[1].rect.min().y);
        }
        if f.grounded {
            break;
        }
    }
    assert!(cleared.is_some(), "the platform counts again once below it");
    let f = get(&world, id);
    assert!(f.grounded && f.ground == 0, "fell to the main platform");

    // And it can be landed on again: jump back up.
    settle(&mut world, id, &rules);
    jump(&mut world, id, &rules, 0);
    frames_to_land(&mut world, id, &rules);
    assert_eq!(get(&world, id).ground, 1);
}

#[test]
fn a_drop_keeps_horizontal_speed_within_air_speed() {
    let (mut world, id, rules) = setup();
    jump(&mut world, id, &rules, 0);
    frames_to_land(&mut world, id, &rules);
    settle(&mut world, id, &rules);
    step(&mut world, &[RIGHT], &rules); // dashing on the plank
    assert_eq!(get(&world, id).velocity.x, rules.characters[0].dash_speed);
    step(&mut world, &[RIGHT | DOWN], &rules);
    let f = get(&world, id);
    assert!(!f.grounded);
    assert!(
        f.velocity.x <= rules.characters[0].air_speed,
        "clamped to air speed"
    );
}

#[test]
fn down_does_nothing_on_solid_ground_and_holding_it_does_not_repeat() {
    let (mut world, id, rules) = setup();
    step(&mut world, &[DOWN], &rules);
    assert!(get(&world, id).grounded, "the main platform is solid");

    // Jump onto the left platform holding down the whole way: landing while
    // down is held is not a press, so the fighter stays up.
    jump(&mut world, id, &rules, DOWN);
    let mut n = 0;
    while !get(&world, id).grounded {
        step(&mut world, &[DOWN], &rules);
        n += 1;
        assert!(n < 100);
    }
    for _ in 0..10 {
        step(&mut world, &[DOWN], &rules);
    }
    let f = get(&world, id);
    assert!(f.grounded && f.ground == 1, "held down doesn't drop");
    step(&mut world, &[0], &rules);
    step(&mut world, &[DOWN], &rules);
    assert!(!get(&world, id).grounded, "a new press does");
}

#[test]
fn ecb_is_rollback_state() {
    let (mut world, id, rules) = setup();
    let mut registry = rollback_net::registry::RollbackRegistry::new();
    fighter_sim::register(&mut registry);
    let before = world.checksum(&registry.world_checksum_fn());
    set(&mut world, id, |f| {
        f.ecb = Ecb {
            top: f.ecb.top + Fx::ONE,
            ..f.ecb
        }
    });
    let after = world.checksum(&registry.world_checksum_fn());
    assert_ne!(before, after, "a different ECB is a different state");
    let _ = rules;
}

#[test]
fn the_diamond_is_widest_at_its_side_points() {
    let e = fighter_sim::default_character().ecb_air;
    let (one, below) = (Fx::ONE, -Fx::ONE);
    assert_eq!(e.half_width_between(below, one), e.half_width);
    assert_eq!(e.half_width_between(below, e.bottom), Fx::ZERO);
    assert_eq!(e.half_width_between(e.top, Fx::from_int(3)), Fx::ZERO);
    let half_up = (e.bottom + e.side_y) / 2;
    let w = e.half_width_between(below, half_up);
    assert!((w - e.half_width / 2).abs() < Fx::from_ratio(1, 1000));
}

/// The corner of the stage is below the side points and above the bottom
/// one: it must stop a fighter too, not let it drift in and then throw it
/// out through the wall.
#[test]
fn a_corner_stops_a_fighter_below_floor_level() {
    let rules = Rules::default();
    let edge = rules.stage.platforms[0].rect.max().x;
    for speed in [Fx::from_ratio(3, 100), Fx::from_ratio(18, 100)] {
        let mut f = Fighter {
            position: Vec2Fx::new(edge + Fx::from_ratio(3, 10), -Fx::from_ratio(29, 100)),
            action: Action::Fall,
            ecb: rules.characters[0].ecb_air,
            ..Default::default()
        };
        for _ in 0..60 {
            f.velocity.x = -speed;
            let (from, ecb) = (f.position, f.ecb);
            f.velocity.y = -Fx::from_ratio(1, 100);
            f.position += f.velocity;
            fighter_sim::stage::collide(&mut f, from, ecb, &rules.characters[0], &rules.stage);
            assert!(f.position.x > edge, "{:?}", f.position);
            assert!((f.position.x - from.x).abs() <= speed, "jumped");
        }
    }
}
