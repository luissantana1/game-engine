/// Test client for the network transport layer.
///
/// Usage:
///   cargo run --example test-client -- <server_addr> <player_name> [duration_secs]
///
/// Example:
///   cargo run --example test-client -- 127.0.0.1:8765 Player1 30
///
/// This connects to a server, sends dummy inputs at ~60Hz, and prints all events.
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use rollback_net::client::{ClientEvent, ClientSession};

fn parse_args() -> (SocketAddr, String, u64) {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("Usage: test-client <server_addr> <player_name> [duration_secs]");
        eprintln!("  server_addr   e.g. 127.0.0.1:8765");
        eprintln!("  player_name   e.g. Player1");
        eprintln!("  duration_secs e.g. 30 (default: 10)");
        std::process::exit(1);
    }
    let addr: SocketAddr = args[1].parse().expect("invalid server address");
    let name = args[2].clone();
    let duration: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(10);
    (addr, name, duration)
}

fn main() {
    let (server_addr, player_name, duration_secs) = parse_args();

    println!("[client] connecting to {server_addr} as '{player_name}'...");
    let mut client = ClientSession::connect(server_addr, &player_name).expect("failed to connect");

    let start = Instant::now();
    let deadline = start + Duration::from_secs(duration_secs);
    let mut frame: u64 = 0;
    let mut last_ping_log = Instant::now();
    let mut connected = false;

    while Instant::now() < deadline {
        // Send dummy inputs every ~16ms (simulating 60fps)
        let now = Instant::now();
        if now.duration_since(start).as_millis() as u64 >= frame * 16 {
            let inputs = rollback_net::peer::PlayerInput {
                buttons: frame as u32,
                analog_x: (frame as f32 * 0.01).sin(),
                analog_y: (frame as f32 * 0.01).cos(),
            };
            client.send_inputs(frame, inputs);
            frame += 1;
        }

        // Poll for events
        for event in client.poll_events() {
            match event {
                ClientEvent::Connected {
                    peer_id,
                    session_id,
                } => {
                    println!("[client] CONNECTED! peer_id={peer_id} session_id={session_id}");
                    connected = true;
                }
                ClientEvent::ReceivedInputs {
                    frame,
                    source_peer,
                    inputs,
                } => {
                    println!(
                        "[client] recv frame={frame} from peer={source_peer} \
                         buttons={:08b} analog=({:.2},{:.2})",
                        inputs.buttons, inputs.analog_x, inputs.analog_y,
                    );
                }
                ClientEvent::ChecksumRequest { frame } => {
                    println!("[client] checksum request for frame {frame}");
                }
                ClientEvent::Disconnected { reason } => {
                    println!("[client] DISCONNECTED: {reason}");
                    return;
                }
            }
        }

        // Log RTT every 5 seconds
        if last_ping_log.elapsed() >= Duration::from_secs(5) {
            let state = client.state();
            let rtt = client.rtt_ms();
            let status = if connected { "connected" } else { "connecting" };
            println!("[client] status={status} state={state:?} rtt={rtt:.1}ms frame={frame}");
            last_ping_log = Instant::now();
        }

        std::thread::sleep(Duration::from_millis(1));
    }

    println!("[client] test finished, disconnecting...");
    client.disconnect();
    let elapsed = start.elapsed();
    println!(
        "[client] done. sent {frame} frames in {}.{:03}s",
        elapsed.as_secs(),
        elapsed.subsec_millis()
    );
}
