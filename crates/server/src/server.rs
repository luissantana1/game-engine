use std::net::SocketAddr;
use std::time::Duration;

use rollback_net::error::NetError;
use rollback_net::peer::PeerId;
use rollback_net::transport::{Packet, UdpTransport, deserialize_packet, serialize_packet};

use crate::session::{MatchSession, SessionEvent};

pub use crate::session::ConnectedPeer;

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub bind_addr: SocketAddr,
    pub max_players_per_session: u8,
    pub max_sessions: u8,
    pub require_version: String,
    pub disconnect_timeout_secs: u64,
    pub session_idle_timeout_secs: u64,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind_addr: SocketAddr::from(([0, 0, 0, 0], 8765)),
            max_players_per_session: 8,
            max_sessions: 4,
            require_version: env!("CARGO_PKG_VERSION").to_string(),
            disconnect_timeout_secs: 10,
            session_idle_timeout_secs: 300,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ServerEvent {
    PlayerJoined {
        session_id: u64,
        peer_id: PeerId,
        player_name: String,
    },
    PlayerDisconnected {
        session_id: u64,
        peer_id: PeerId,
        reason: String,
    },
    SessionCreated {
        session_id: u64,
        peer_count: u8,
    },
    SessionClosed {
        session_id: u64,
        reason: String,
    },
}

pub struct ServerStats {
    pub active_sessions: usize,
    pub total_players: usize,
    pub bytes_sent: u64,
    pub bytes_received: u64,
    pub packets_received: u64,
}

pub struct GameServer {
    config: ServerConfig,
    transport: UdpTransport,
    sessions: Vec<MatchSession>,
    next_session_id: u64,
    bytes_sent: u64,
    bytes_received: u64,
    packets_received: u64,
    running: bool,
}

impl GameServer {
    pub fn new(config: ServerConfig) -> Self {
        let bind_addr = config.bind_addr;
        Self {
            config,
            transport: UdpTransport::bind(bind_addr).expect("failed to bind"),
            sessions: Vec::new(),
            next_session_id: 1,
            bytes_sent: 0,
            bytes_received: 0,
            packets_received: 0,
            running: false,
        }
    }

    pub fn listen(&mut self) -> Result<(), NetError> {
        let addr = self.transport.local_addr()?;
        tracing::info!("server listening on {addr}");
        self.running = true;
        Ok(())
    }

    pub fn poll(&mut self) -> Vec<ServerEvent> {
        let mut events = Vec::new();
        if !self.running {
            return events;
        }

        events.extend(self.check_session_timeouts());

        let mut buf = [0u8; 4096];
        loop {
            match self.transport.recv_from(&mut buf) {
                Ok((len, addr)) => {
                    self.bytes_received += len as u64;
                    self.packets_received += 1;
                    let data = &buf[..len];
                    match deserialize_packet(data) {
                        Ok(packet) => {
                            if let Some(mut packet_events) = self.handle_packet(packet, addr) {
                                events.append(&mut packet_events);
                            }
                        }
                        Err(e) => {
                            tracing::warn!("invalid packet from {addr}: {e}");
                        }
                    }
                }
                Err(_) => break,
            }
        }

        events
    }

    fn handle_packet(&mut self, packet: Packet, addr: SocketAddr) -> Option<Vec<ServerEvent>> {
        match packet {
            Packet::JoinRequest {
                player_name,
                ref version,
            } => {
                if *version != self.config.require_version {
                    tracing::warn!(
                        "version mismatch from {addr}: got {version}, expected {}",
                        self.config.require_version
                    );
                    let kick = Packet::Kick {
                        reason: format!(
                            "version mismatch: server requires {}",
                            self.config.require_version
                        ),
                    };
                    if let Ok(bytes) = serialize_packet(&kick) {
                        self.transport.send_to(&bytes, addr).ok();
                    }
                    return None;
                }
                Some(self.handle_join(addr, player_name))
            }
            _ => {
                // All other packets need a session context
                let session_id = self
                    .sessions
                    .iter()
                    .position(|s| s.peers().any(|p| p.addr == addr));
                match session_id {
                    Some(idx) => {
                        let session = &mut self.sessions[idx];
                        let peer_id = session
                            .peers()
                            .find(|p| p.addr == addr)
                            .map(|p| p.peer_id)
                            .unwrap_or(0);
                        let session_events = session
                            .handle_packet(peer_id, packet, &self.transport)
                            .unwrap_or_default();
                        let server_events: Vec<ServerEvent> = session_events
                            .into_iter()
                            .filter_map(|e| match e {
                                SessionEvent::PlayerDisconnected { peer_id, reason } => {
                                    Some(ServerEvent::PlayerDisconnected {
                                        session_id: session.id(),
                                        peer_id,
                                        reason,
                                    })
                                }
                                _ => None,
                            })
                            .collect();
                        Some(server_events)
                    }
                    None => {
                        tracing::warn!("packet from unknown peer {addr}");
                        None
                    }
                }
            }
        }
    }

    fn handle_join(&mut self, addr: SocketAddr, player_name: String) -> Vec<ServerEvent> {
        // Try to add to existing session with space
        for session in &mut self.sessions {
            if session.peer_count() < self.config.max_players_per_session as usize {
                match session.add_peer(
                    addr,
                    player_name.clone(),
                    self.config.max_players_per_session,
                ) {
                    Ok(peer_id) => {
                        let accept = Packet::JoinAccept {
                            peer_id,
                            session_id: session.id(),
                            server_tick_rate: 60,
                        };
                        if let Ok(bytes) = serialize_packet(&accept) {
                            self.transport.send_to(&bytes, addr).ok();
                            self.bytes_sent += bytes.len() as u64;
                        }

                        return vec![ServerEvent::PlayerJoined {
                            session_id: session.id(),
                            peer_id,
                            player_name,
                        }];
                    }
                    Err(e) => {
                        tracing::warn!("failed to add peer to session: {e}");
                        let kick = Packet::Kick {
                            reason: format!("session error: {e}"),
                        };
                        if let Ok(bytes) = serialize_packet(&kick) {
                            self.transport.send_to(&bytes, addr).ok();
                        }
                        return vec![];
                    }
                }
            }
        }

        // Create new session
        let session_id = self.next_session_id;
        self.next_session_id += 1;
        let session = MatchSession::new(session_id, addr, player_name.clone());
        let peer_id = 1;

        let accept = Packet::JoinAccept {
            peer_id,
            session_id,
            server_tick_rate: 60,
        };
        if let Ok(bytes) = serialize_packet(&accept) {
            self.transport.send_to(&bytes, addr).ok();
            self.bytes_sent += bytes.len() as u64;
        }

        self.sessions.push(session);
        vec![
            ServerEvent::SessionCreated {
                session_id,
                peer_count: 1,
            },
            ServerEvent::PlayerJoined {
                session_id,
                peer_id,
                player_name,
            },
        ]
    }

    fn check_session_timeouts(&mut self) -> Vec<ServerEvent> {
        let mut events = Vec::new();
        let disconnect_timeout = Duration::from_secs(self.config.disconnect_timeout_secs);
        let idle_timeout = Duration::from_secs(self.config.session_idle_timeout_secs);

        self.sessions.retain_mut(|session| {
            let timeout_events = session.check_timeouts(disconnect_timeout);
            for event in timeout_events {
                match event {
                    SessionEvent::PlayerDisconnected { peer_id, reason } => {
                        events.push(ServerEvent::PlayerDisconnected {
                            session_id: session.id(),
                            peer_id,
                            reason,
                        });
                    }
                    _ => {}
                }
            }

            if session.is_empty() || session.idled_secs() > idle_timeout.as_secs_f64() {
                let reason = if session.is_empty() {
                    "all players disconnected"
                } else {
                    "session idle timeout"
                };
                events.push(ServerEvent::SessionClosed {
                    session_id: session.id(),
                    reason: reason.to_string(),
                });
                false // remove
            } else {
                true // keep
            }
        });

        events
    }

    pub fn shutdown(&mut self) {
        self.running = false;
        for session in &self.sessions {
            let disconnect = Packet::Kick {
                reason: "server shutting down".to_string(),
            };
            session.broadcast(&disconnect, &self.transport);
        }
        self.sessions.clear();
        tracing::info!("server shut down");
    }

    pub fn stats(&self) -> ServerStats {
        let total_players: usize = self.sessions.iter().map(|s| s.peer_count()).sum();
        ServerStats {
            active_sessions: self.sessions.len(),
            total_players,
            bytes_sent: self.bytes_sent,
            bytes_received: self.bytes_received,
            packets_received: self.packets_received,
        }
    }
}
