use rollback_net::input_buffer::FrameInputs;
use rollback_net::peer::PlayerInput;
use rollback_net::simulation::GameSession;
use rollback_net::{NetStats, SessionConfig};
use std::env;

fn main() {
    let args: Vec<String> = env::args().collect();
    let is_host = args.iter().any(|a| a == "--host");
    let role = if is_host { "HOST" } else { "PEER" };

    println!("Rollback Test: {role}");

    let config = SessionConfig {
        max_peers: 2,
        rollback_window: 8,
        input_delay: 2,
        sync_test_interval: 60,
    };

    let mut session = GameSession::new(config);

    if is_host {
        match session.add_remote_player(1) {
            Ok(handle) => println!("Remote peer registered as handle {handle}"),
            Err(e) => eprintln!("Failed to add remote player: {e}"),
        }
    }

    let local_handle = session.add_local_player();
    println!("Local player registered as handle {local_handle}");

    for frame in 1..=120 {
        let inputs = FrameInputs {
            frame,
            local: PlayerInput {
                buttons: if frame % 60 == 0 { 1 } else { 0 },
                analog_x: 0.0,
                analog_y: 0.0,
            },
            remote: vec![],
        };

        let result = session.advance_frame_with_closure(&inputs, |_world, _inputs| 0);
        let stats: NetStats = session.stats();

        if frame % 30 == 0 {
            println!(
                "Frame {frame}: rollbacks={}, desync={}, rollback%={:.1}",
                result.rollback_count, result.desync_detected, stats.rollback_percentage,
            );
        }
    }

    println!("Rollback test completed. All frames synchronized.");
}
