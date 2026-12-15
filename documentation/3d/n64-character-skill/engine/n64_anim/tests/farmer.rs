use n64_anim::{Character, Pose, StateMachine};

fn farmer() -> Character {
    Character::load_glb(include_bytes!("data/farmer.glb")).unwrap()
}

#[test]
fn loads_skeleton_and_clips() {
    let ch = farmer();
    assert_eq!(ch.skeleton.names.len(), 16);
    assert_eq!(ch.skeleton.names[0], "root");
    for c in ["idle", "walk", "walk_inplace", "chop", "jump"] {
        assert!(ch.clip(c).is_some(), "missing clip {c}");
    }
    let chop = &ch.clips[ch.clip("chop").unwrap()];
    assert!(!chop.looping);
    assert!(chop.events.iter().any(|e| e.name == "hit" && (e.t - 0.38).abs() < 1e-4));
}

#[test]
fn walk_cycle_fires_each_footstep_once_per_cycle() {
    let ch = farmer();
    let mut p = n64_anim::ClipPlayer::new(ch.clip("walk").unwrap());
    let mut ev = vec![];
    let mut travel = glam::Vec3::ZERO;
    for _ in 0..(60 * 3) {
        travel += p.advance(&ch, 1.0 / 60.0, &mut ev);
    }
    let l = ev.iter().filter(|e| e.name == "footstep_l").count();
    let r = ev.iter().filter(|e| e.name == "footstep_r").count();
    assert_eq!((l, r), (3, 3), "3 s of walking = 3 cycles");
    assert!((travel.z - 3.0 * 0.62).abs() < 0.02, "root motion {travel:?}");
}

#[test]
fn state_machine_attack_then_idle() {
    let ch = farmer();
    let mut sm = StateMachine::new(&ch, include_str!("data/farmer.states.json")).unwrap();
    let mut pose = Pose::rest(&ch.skeleton);
    sm.fire("attack");
    let mut names = vec![];
    for _ in 0..120 {
        let out = sm.update(&ch, 1.0 / 60.0);
        names.extend(out.events.into_iter().map(|e| e.name));
        sm.pose(&ch, &mut pose);
        assert!(pose.joint_matrices(&ch.skeleton).iter().all(|m| m.is_finite()));
    }
    assert_eq!(names, ["swing", "hit", "cancel_window"]);
    assert_eq!(sm.state(), "idle");
}
