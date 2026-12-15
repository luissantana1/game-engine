//! cargo run --example simulate -- tests/data/farmer.glb tests/data/farmer.states.json
//! cargo run --example simulate -- tests/data/farmer.glb pose jump 0.5     (joint world positions as JSON)
use n64_anim::{Character, Pose, StateMachine};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ch = Character::load_glb(&std::fs::read(&args[1]).expect("read glb")).expect("load glb");

    if args.get(2).map(|s| s.as_str()) == Some("pose") {
        let clip = &ch.clips[ch.clip(&args[3]).expect("clip")];
        let t: f32 = args[4].parse().unwrap();
        let mut pose = Pose::rest(&ch.skeleton);
        clip.sample(&ch.skeleton, t, &mut pose);
        let g = pose.globals(&ch.skeleton);
        let items: Vec<String> = ch.skeleton.names.iter().zip(&g)
            .map(|(n, m)| { let p = m.w_axis; format!("\"{}\": [{:.5}, {:.5}, {:.5}]", n, p.x, p.y, p.z) })
            .collect();
        println!("{{{}}}", items.join(", "));
        return;
    }

    println!("skeleton: {} joints; clips:", ch.skeleton.names.len());
    for c in &ch.clips {
        println!("  {:<13} {:.2}s loop={} root_motion={} events={:?}", c.name, c.duration, c.looping, c.root_motion,
                 c.events.iter().map(|e| format!("{}@{}", e.name, e.t)).collect::<Vec<_>>());
    }
    let json = std::fs::read_to_string(&args[2]).expect("read states");
    let mut sm = StateMachine::new(&ch, &json).expect("states");
    let mut pose = Pose::rest(&ch.skeleton);
    let dt = 1.0 / 60.0;
    let mut pos = glam::Vec3::ZERO;
    println!("\nsimulation at 60 fps (state: {})", sm.state());
    for frame in 0..(60 * 7) {
        let t = frame as f32 * dt;
        // scripted input
        sm.set_float("speed", if (1.0..3.2).contains(&t) || (5.2..6.0).contains(&t) { 0.62 } else { 0.0 });
        if (t - 1.8).abs() < dt / 2.0 { sm.fire("attack"); println!("{t:6.2}s  input: attack"); }
        if (t - 2.25).abs() < dt / 2.0 { sm.fire("attack"); println!("{t:6.2}s  input: attack (combo)"); }
        if (t - 4.0).abs() < dt / 2.0 { sm.fire("jump"); println!("{t:6.2}s  input: jump"); }
        let out = sm.update(&ch, dt);
        pos += out.root_delta;
        if let Some((a, b)) = &out.changed { println!("{t:6.2}s  state {a} -> {b}"); }
        for e in &out.events { println!("{t:6.2}s    event {}:{} (clip t={}) {}", e.clip, e.name, e.t,
                                        if e.data.is_null() { String::new() } else { e.data.to_string() }); }
        sm.pose(&ch, &mut pose);
        let m = pose.joint_matrices(&ch.skeleton);
        assert!(m.iter().all(|x| x.is_finite()), "non-finite joint matrix at {t}");
    }
    println!("\nfinal state {} ; root motion accumulated {:?}", sm.state(), pos);
}
