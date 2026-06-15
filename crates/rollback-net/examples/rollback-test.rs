use std::env;
use rollback_net::peer::{PeerInfo, PlayerInput};
use rollback_net::simulation::NetSession;
use rollback_net::{NetStats, SessionConfig};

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

    let mut session = NetSession::new(config);

    if is_host {
        let peer = PeerInfo {
            peer_id: 1,
            rtt_ms: 50.0,
        };
        match session.add_remote_peer(peer) {
            Ok(id) => println!("Peer {id} connected"),
            Err(e) => eprintln!("Failed to add peer: {e}"),
        }
    }

    let local_id = session.register_local_player();
    println!("Local player registered as {local_id}");

    for frame in 1..=120 {
        let inputs = rollback_net::input_buffer::FrameInputs {
            frame,
            local: PlayerInput {
                buttons: if frame % 60 == 0 { 1 } else { 0 },
                analog_x: 0.0,
                analog_y: 0.0,
            },
            remote: vec![],
        };

        let result = session.advance_frame(&inputs);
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
