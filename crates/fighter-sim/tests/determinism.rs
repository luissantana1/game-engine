//! Random players: the same buttons always give the same match (T-671),
//! also when every frame is rolled back and played again (T-672), and the
//! match never gets into a state that makes no sense.

mod common;

use std::collections::BTreeSet;

use common::{Random, Script, hold, rules, state};
use ecs_core::world::World;
use fighter_sim::defaults::{Platform, PlatformKind};
use fighter_sim::{
    Action, Fighter, Fx, MatchPhase, MatchState, Rules, add_systems, match_flow, register,
    spawn_match, step,
};
use proptest::prelude::*;
use rollback_net::PlayerInput;
use rollback_net::ggrs_session::GgrsGameSession;
use rollback_net::input_buffer::FrameInputs;
use rollback_net::registry::RollbackRegistry;
use rollback_net::schedule::{FrameMeta, RollbackSchedule, SystemLabel};

const FRAMES: usize = 600;

fn script() -> impl Strategy<Value = Script> {
    let part = (0..1000usize, 0..1000usize, 1..40u16).prop_map(|(d, a, n)| (hold(d, a), n));
    prop::collection::vec(part, 20..80)
}

fn scripts() -> impl Strategy<Value = Vec<Script>> {
    prop::collection::vec(script(), 2..=4)
}

/// Each player's buttons, frame by frame; a script that ends starts over.
fn timeline(scripts: &[Script]) -> Vec<Vec<u32>> {
    let mut players: Vec<_> = scripts
        .iter()
        .map(|s| {
            s.iter()
                .flat_map(|(b, n)| std::iter::repeat_n(*b, *n as usize))
                .cycle()
        })
        .collect();
    (0..FRAMES)
        .map(|_| players.iter_mut().map(|p| p.next().unwrap()).collect())
        .collect()
}

fn checksum(world: &World) -> u64 {
    let mut registry = RollbackRegistry::new();
    register(&mut registry);
    let sum = registry.world_checksum_fn();
    world.save_snapshot_with_checksum(0, &sum).checksum
}

/// Whether any corner of the fighter's diamond is inside a solid platform.
fn in_a_solid(f: &Fighter, rules: &Rules) -> bool {
    let e = &f.ecb;
    let corners = [
        e.bottom_point(f.position),
        e.top_point(f.position),
        e.left_point(f.position),
        e.right_point(f.position),
    ];
    let solid = |p: &&Platform| p.kind == PlatformKind::Solid;
    rules.stage.platforms.iter().filter(solid).any(|p| {
        let (lo, hi) = (p.rect.min(), p.rect.max());
        corners
            .iter()
            .any(|c| c.x > lo.x && c.x < hi.x && c.y > lo.y && c.y < hi.y)
    })
}

/// What is wrong with the match, if anything.
fn nonsense(m: &MatchState, fighters: &[Fighter], rules: &Rules) -> Option<String> {
    let far = Fx::from_int(50);
    for f in fighters {
        let c = fighter_sim::defaults::of(&rules.characters, f);
        let partner = f.partner.checked_sub(1).map(|p| &fighters[p as usize]);
        let grabbing = matches!(
            f.action,
            Action::Hold | Action::Pummel | Action::Throw { .. }
        );
        let held = matches!(f.action, Action::Grabbed | Action::Thrown);
        // Everything else ends by itself.
        let lasting = matches!(
            f.action,
            Action::Idle
                | Action::Walk
                | Action::Run
                | Action::Teeter
                | Action::Fall
                | Action::Helpless
                | Action::Shield
                | Action::Defeated
        );
        // Nor do these collide with the stage.
        let hanging = matches!(
            f.action,
            Action::LedgeHang | Action::LedgeClimb | Action::LedgeRoll | Action::LedgeAttack { .. }
        );
        let collides = !held && !hanging && f.hitlag == 0;
        let ground = rules.stage.platforms.get(f.ground as usize);
        let problem = if f.position.x.abs() > far || f.position.y.abs() > far {
            "far outside the arena"
        } else if f.damage < Fx::ZERO {
            "damage below 0"
        } else if f.shield < Fx::ZERO || f.shield > c.shield.max {
            "shield out of range"
        } else if f.stocks > rules.flow.stocks {
            "too many lives"
        } else if f.partner as usize > fighters.len() || f.partner == f.player + 1 {
            "holds nobody or itself"
        } else if partner.is_some_and(|p| p.partner != f.player + 1) {
            "one half of a hold"
        } else if held && partner.is_none() {
            "held by nobody"
        } else if grabbing && partner.is_none() && !matches!(f.action, Action::Throw { .. }) {
            "holding nobody"
        } else if !lasting && f.action_frame > 600 {
            "stuck"
        } else if f.grounded
            // Carried by the one holding them, or about to fly off.
            && !held && !(f.action == Action::Hitstun && f.hitlag > 0)
            && ground.is_none_or(|g| f.position.y != g.top() || !g.spans(f.position.x))
        {
            "standing on nothing"
        } else if collides && in_a_solid(f, rules) {
            "inside the stage"
        } else {
            continue;
        };
        return Some(format!("frame {}: {problem}: {f:#?}", m.frame));
    }
    None
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn the_same_buttons_give_the_same_match(scripts in scripts()) {
        let rules = rules();
        let buttons = timeline(&scripts);
        let players = scripts.len() as u8;
        let mut a = World::new();
        spawn_match(&mut a, players, &rules);
        // The other world holds the same fighters, stored the other way
        // round.
        let mut b = World::new();
        for p in (0..players).rev() {
            let e = b.spawn(());
            b.add_component(e, match_flow::new_fighter(p, &rules));
        }
        let e = b.spawn(());
        b.add_component(e, state(&a).0);
        // And one stored the same way, to compare checksums.
        let mut c = World::new();
        spawn_match(&mut c, players, &rules);
        for held in &buttons {
            for world in [&mut a, &mut b, &mut c] {
                step(world, held, &rules);
            }
            let (m, fighters) = state(&a);
            prop_assert_eq!(&(m, fighters.clone()), &state(&b));
            prop_assert_eq!(checksum(&a), checksum(&c));
            let wrong = nonsense(&m, &fighters, &rules);
            prop_assert!(wrong.is_none(), "{}", wrong.unwrap());
        }
    }
}

/// Plays `buttons` in a session that goes back 7 frames every frame and
/// compares the results. Returns the first frame that came out different.
fn sync_test(buttons: &[Vec<u32>], extra: impl Fn(&mut RollbackSchedule)) -> Option<u64> {
    let (rules, players) = (rules(), buttons[0].len());
    let mut registry = RollbackRegistry::new();
    register(&mut registry);
    let mut schedule = RollbackSchedule::new();
    add_systems(&mut schedule, rules.clone());
    extra(&mut schedule);
    let mut session = GgrsGameSession::new_synctest(players, 0, 7, schedule, registry).unwrap();
    spawn_match(session.world_mut(), players as u8, &rules);
    let mut plain = World::new();
    spawn_match(&mut plain, players as u8, &rules);
    for (frame, held) in buttons.iter().enumerate() {
        for (p, b) in held.iter().enumerate() {
            let input = PlayerInput {
                buttons: *b,
                ..Default::default()
            };
            session.add_local_input(p, input);
        }
        let result = session.advance_frame();
        assert_eq!(result.events, [], "frame {frame}");
        step(&mut plain, held, &rules);
        if result.desync_detected || state(session.world()) != state(&plain) {
            return Some(frame as u64);
        }
    }
    None
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn going_back_seven_frames_changes_nothing(scripts in scripts()) {
        prop_assert_eq!(sync_test(&timeline(&scripts), |_| {}), None);
    }
}

#[test]
fn the_sync_test_notices_state_that_is_not_saved() {
    let buttons = timeline(&[vec![(0, 1)], vec![(0, 1)]]);
    let found = sync_test(&buttons, |schedule| {
        // A counter that doesn't go back with the match.
        let mut calls = 0;
        let system = move |world: &mut World, _: &FrameInputs, _: &FrameMeta| {
            calls += 1;
            let id = world.query::<Fighter>().next().unwrap().0;
            world.get_mut::<Fighter>(id).unwrap().damage = Fx::from_int(calls);
            0
        };
        schedule.add_system(SystemLabel::new("broken"), Box::new(system));
    });
    assert!(found.is_some());
}

/// The random players must do everything there is, or the tests above
/// would prove little.
#[test]
fn random_players_reach_every_action() {
    const ALL: [&str; 34] = [
        "Aerial",
        "AirDodge",
        "Attack",
        "Dash",
        "Defeated",
        "Dizzy",
        "Fall",
        "Grab",
        "GrabRelease",
        "Grabbed",
        "Helpless",
        "Hitstun",
        "Hold",
        "Idle",
        "Jump",
        "JumpSquat",
        "Landing",
        "LedgeAttack",
        "LedgeClimb",
        "LedgeHang",
        "LedgeRoll",
        "Pummel",
        "Roll",
        "Run",
        "RunBrake",
        "RunTurn",
        "Shield",
        "ShieldDrop",
        "SpotDodge",
        "Teeter",
        "Throw",
        "Thrown",
        "Walk",
        "rematch",
    ];
    let mut seen = BTreeSet::new();
    for seed in 0..40 {
        let mut rules = rules();
        if seed % 4 == 0 {
            // Nobody holds a whole shield long enough to break it.
            let shield = &mut rules.characters[0].shield;
            (shield.max, shield.after_break) = (Fx::from_int(6), Fx::from_int(3));
        }
        let mut random = Random(seed);
        let players = 2 + seed as usize % 3;
        let buttons: Vec<_> = (0..players).map(|_| random.buttons(3600)).collect();
        let mut world = World::new();
        spawn_match(&mut world, players as u8, &rules);
        let mut over = false;
        for frame in 0..3600 {
            let held: Vec<u32> = buttons.iter().map(|b| b[frame]).collect();
            step(&mut world, &held, &rules);
            let (m, fighters) = state(&world);
            let wrong = nonsense(&m, &fighters, &rules);
            assert!(wrong.is_none(), "seed {seed}: {}", wrong.unwrap());
            for f in &fighters {
                let name = format!("{:?}", f.action);
                seen.insert(name.split([' ', '{']).next().unwrap().to_string());
            }
            let finished = matches!(m.phase, MatchPhase::Finished { .. });
            if over && !finished {
                seen.insert("rematch".into());
            }
            over = finished;
        }
        // To compare machines or build settings: run with --nocapture.
        println!("seed {seed}: {:016x}", checksum(&world));
    }
    let missing: Vec<_> = ALL.iter().filter(|a| !seen.contains(**a)).collect();
    assert!(missing.is_empty(), "never happened: {missing:?}");
}
