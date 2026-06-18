use std::net::SocketAddr;

use server::{GameServer, ServerConfig, ServerEvent};

fn main() {
    tracing_subscriber::fmt::init();

    let port: u16 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(8765);

    let config = ServerConfig {
        bind_addr: SocketAddr::from(([0, 0, 0, 0], port)),
        ..ServerConfig::default()
    };

    tracing::info!("starting game server on port {port}");

    let mut server = GameServer::new(config);
    if let Err(e) = server.listen() {
        tracing::error!("failed to start server: {e}");
        return;
    }

    let mut last_stats = std::time::Instant::now();

    loop {
        for event in server.poll() {
            match event {
                ServerEvent::PlayerJoined {
                    session_id,
                    peer_id,
                    player_name,
                } => {
                    tracing::info!(
                        "player '{player_name}' (peer {peer_id}) joined session {session_id}"
                    );
                }
                ServerEvent::PlayerDisconnected {
                    session_id,
                    peer_id,
                    reason,
                } => {
                    tracing::info!(
                        "peer {peer_id} disconnected from session {session_id}: {reason}"
                    );
                }
                ServerEvent::SessionCreated {
                    session_id,
                    peer_count,
                } => {
                    tracing::info!("session {session_id} created ({peer_count} players)");
                }
                ServerEvent::SessionClosed { session_id, reason } => {
                    tracing::info!("session {session_id} closed: {reason}");
                }
            }
        }

        // Print stats every 10 seconds
        if last_stats.elapsed().as_secs() >= 10 {
            let stats = server.stats();
            tracing::info!(
                "sessions={} players={} sent={} recv={} pkts={}",
                stats.active_sessions,
                stats.total_players,
                stats.bytes_sent,
                stats.bytes_received,
                stats.packets_received,
            );
            last_stats = std::time::Instant::now();
        }

        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
