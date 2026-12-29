//! Character and stage files (`fighter_sim::data`, `fighter_sim::validate`).

use ecs_core::StableHash;
use ecs_core::world::World;
use fighter_sim::data::{self, DataError, fingerprint, to_json};
use fighter_sim::{
    Action, Fighter, Fx, MatchState, Rules, default_character, default_stage, spawn_match, step,
};
use rollback_net::input::INPUT_RIGHT;

/// The default character's file with one piece of text replaced.
fn edited(from: &str, to: &str) -> Result<fighter_sim::CharacterDef, DataError> {
    let json = to_json(&default_character());
    assert!(json.contains(from), "{from}");
    data::character(&json.replacen(from, to, 1))
}

fn problem(from: &str, to: &str) -> String {
    edited(from, to).unwrap_err().to_string()
}

#[test]
fn definitions_survive_being_written_and_read() {
    let c = default_character();
    assert_eq!(data::character(&to_json(&c)).unwrap(), c);
    let s = default_stage();
    assert_eq!(data::stage(&to_json(&s)).unwrap(), s);
}

#[test]
fn every_fixed_point_value_reads_back_exactly() {
    for raw in (-70_000..70_000)
        .chain([i32::MAX - 65_536, i32::MIN + 1])
        .chain((0..500).map(|i| i * 4_000_037))
    {
        let v = Fx::from_raw(raw);
        if v >= Fx::from_int(32_767) {
            continue;
        }
        let text = serde_json::to_string(&v).unwrap();
        assert_eq!(serde_json::from_str::<Fx>(&text).unwrap(), v, "{text}");
    }
}

#[test]
fn decimals_become_what_the_code_would_write() {
    for (text, v) in [
        ("0.003", Fx::from_ratio(3, 1000)),
        ("-2.2", Fx::from_ratio(-11, 5)),
        ("12", Fx::from_int(12)),
        ("0.5", Fx::HALF),
    ] {
        assert_eq!(serde_json::from_str::<Fx>(text).unwrap(), v);
    }
    for text in ["40000", "-1e9", "\"fast\""] {
        assert!(serde_json::from_str::<Fx>(text).is_err(), "{text}");
    }
}

#[test]
fn mistakes_in_a_file_are_named() {
    let e = problem("\"gravity\": 0.008,", "");
    assert!(e.contains("missing field `gravity`"), "{e}");
    let e = problem("\"gravity\"", "\"gravty\"");
    assert!(
        e.contains("unknown field `gravty`") && e.contains("line"),
        "{e}"
    );
    let e = problem("\"dash_frames\": 16", "\"dash_frames\": -16");
    assert!(e.contains("-16") && e.contains("line 7"), "{e}");
}

#[test]
fn values_that_cannot_work_are_named() {
    for (from, to, field) in [
        ("\"gravity\": 0.008", "\"gravity\": 0", "gravity"),
        ("\"run_speed\": 0.07", "\"run_speed\": 7", "run_speed"),
        ("\"max_jumps\": 2", "\"max_jumps\": 0", "max_jumps"),
        (
            "\"stun_divisor\": 2",
            "\"stun_divisor\": 0",
            "shield.stun_divisor",
        ),
        ("\"release\": 18", "\"release\": 12", "grab.back.path[2]"),
        (
            "\"angle_deg\": 270",
            "\"angle_deg\": 400",
            "moves[8].hitboxes[0].angle_deg",
        ),
        ("\"name\": \"up_air\"", "\"name\": \"jab\"", "moves[2].name"),
        (
            "\"move_frames\": 22",
            "\"move_frames\": 10",
            "ledge.attack.move_frames",
        ),
    ] {
        let Err(DataError::Invalid(problems)) = edited(from, to) else {
            panic!("{to} was accepted");
        };
        let fields: Vec<&str> = problems.iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, [field], "{to}");
    }
}

#[test]
fn all_problems_are_reported_at_once() {
    let mut c = default_character();
    c.gravity = Fx::ZERO;
    c.moves[0].startup = 0;
    let e = data::character(&to_json(&c)).unwrap_err().to_string();
    assert!(
        e.contains("gravity: ") && e.contains("moves[0].startup: "),
        "{e}"
    );
}

#[test]
fn stages_are_checked_too() {
    let bad = |change: fn(&mut fighter_sim::StageDef)| {
        let mut s = default_stage();
        change(&mut s);
        data::stage(&to_json(&s)).unwrap_err().to_string()
    };
    assert!(bad(|s| s.platforms.clear()).starts_with("platforms: "));
    assert!(bad(|s| s.platforms.swap(0, 1)).starts_with("platforms[0].kind: "));
    assert!(bad(|s| s.spawns[2].x = Fx::from_int(-20)).starts_with("spawns[2]: "));
    assert!(bad(|s| s.spawns[3].x = Fx::from_int(8)).contains("on or above a platform"));
}

#[test]
fn each_player_uses_their_own_character() {
    let mut rules = Rules::default();
    rules.flow.countdown_frames = 0;
    let mut slow = default_character();
    slow.run_speed = Fx::from_ratio(3, 100);
    slow.dash_speed = Fx::from_ratio(3, 100);
    rules.characters.push(slow);
    let mut world = World::new();
    let ids = spawn_match(&mut world, 2, &rules);
    let f = |world: &World, p: usize| *world.get::<Fighter>(ids[p]).unwrap();
    let from = [f(&world, 0).position.x, f(&world, 1).position.x];
    for _ in 0..30 {
        step(&mut world, &[INPUT_RIGHT as u32; 2], &rules);
    }
    let [fast, slow] = [0, 1].map(|p| f(&world, p));
    assert_eq!((fast.action, slow.action), (Action::Run, Action::Run));
    assert!(fast.position.x - from[0] > (slow.position.x - from[1]) * 2);
}

#[test]
fn different_files_show_in_the_match_state() {
    let rules = Rules::default();
    let mut other = rules.clone();
    other.characters[0].moves[3].hitboxes[0].damage += Fx::from_raw(1);
    assert_eq!(fingerprint(&rules), fingerprint(&rules.clone()));
    assert_ne!(fingerprint(&rules), fingerprint(&other));
    let state = |rules: &Rules| {
        let mut world = World::new();
        spawn_match(&mut world, 2, rules);
        *world.query::<MatchState>().next().unwrap().1
    };
    assert_ne!(
        state(&rules).stable_hash_u64(),
        state(&other).stable_hash_u64()
    );
}
