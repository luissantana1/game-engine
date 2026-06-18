use std::net::SocketAddr;
use std::time::{Duration, Instant};

use crate::error::NetError;
use crate::peer::{PeerId, PlayerInput};
use crate::transport::{Packet, UdpTransport, deserialize_packet, serialize_packet};

#[derive(Debug, Clone, PartialEq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected,
    InGame,
}

pub enum ClientEvent {
    Connected {
        peer_id: PeerId,
        session_id: u64,
    },
    ReceivedInputs {
        frame: u64,
        source_peer: PeerId,
        inputs: PlayerInput,
    },
    ChecksumRequest {
        frame: u64,
    },
    Disconnected {
        reason: String,
    },
}

pub struct ClientSession {
    transport: UdpTransport,
    server_addr: SocketAddr,
    state: ConnectionState,
    peer_id: PeerId,
    session_id: u64,
    player_name: String,
    last_heard: Instant,
    rtt_ms: f64,
    pending_ping: Option<(u64, Instant)>,
    local_frame: u64,
}

impl ClientSession {
    pub fn connect(server_addr: SocketAddr, player_name: &str) -> Result<Self, NetError> {
        let bind_addr: SocketAddr = if server_addr.is_ipv4() {
            ([0, 0, 0, 0], 0).into()
        } else {
            ([0, 0, 0, 0, 0, 0, 0, 0], 0).into()
        };
        let transport = UdpTransport::bind(bind_addr)?;
        let mut session = Self {
            transport,
            server_addr,
            state: ConnectionState::Connecting,
            peer_id: 0,
            session_id: 0,
            player_name: player_name.to_string(),
            last_heard: Instant::now(),
            rtt_ms: 0.0,
            pending_ping: None,
            local_frame: 0,
        };
        session.send_join_request()?;
        Ok(session)
    }

    fn send_join_request(&mut self) -> Result<(), NetError> {
        let packet = Packet::JoinRequest {
            player_name: self.player_name.clone(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        };
        let bytes = serialize_packet(&packet)?;
        self.transport.send_to(&bytes, self.server_addr)?;
        Ok(())
    }

    pub fn send_inputs(&mut self, frame: u64, local: PlayerInput) {
        if self.state == ConnectionState::Disconnected {
            return;
        }
        self.local_frame = frame;
        let packet = Packet::InputFrame {
            frame,
            local_inputs: local,
        };
        if let Ok(bytes) = serialize_packet(&packet) {
            self.transport.send_to(&bytes, self.server_addr).ok();
        }
    }

    pub fn poll_events(&mut self) -> Vec<ClientEvent> {
        let mut events = Vec::new();

        if self.state == ConnectionState::Disconnected {
            return events;
        }

        self.send_ping();

        let mut buf = [0u8; 4096];
        loop {
            match self.transport.recv_from(&mut buf) {
                Ok((len, addr)) if addr == self.server_addr => {
                    let data = &buf[..len];
                    match deserialize_packet(data) {
                        Ok(packet) => {
                            if let Some(event) = self.handle_packet(packet) {
                                events.push(event);
                            }
                        }
                        Err(e) => {
                            tracing::warn!("failed to deserialize packet: {e}");
                        }
                    }
                }
                Ok((_, _)) => {
                    // packet from unknown address, ignore
                }
                Err(_) => break,
            }
        }

        if self.state != ConnectionState::Disconnected {
            let elapsed = Instant::now().duration_since(self.last_heard);
            if elapsed > Duration::from_secs(10) {
                events.push(ClientEvent::Disconnected {
                    reason: "connection timed out".to_string(),
                });
                self.state = ConnectionState::Disconnected;
            }
        }

        events
    }

    fn send_ping(&mut self) {
        if self.pending_ping.is_some() {
            return;
        }
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        let packet = Packet::Ping(nonce);
        if let Ok(bytes) = serialize_packet(&packet) {
            if self.transport.send_to(&bytes, self.server_addr).is_ok() {
                self.pending_ping = Some((nonce, Instant::now()));
            }
        }
    }

    fn handle_packet(&mut self, packet: Packet) -> Option<ClientEvent> {
        self.last_heard = Instant::now();
        match packet {
            Packet::JoinAccept {
                peer_id,
                session_id,
                ..
            } => {
                self.peer_id = peer_id;
                self.session_id = session_id;
                self.state = ConnectionState::Connected;
                Some(ClientEvent::Connected {
                    peer_id,
                    session_id,
                })
            }
            Packet::InputFrame {
                frame,
                local_inputs,
            } => Some(ClientEvent::ReceivedInputs {
                frame,
                source_peer: self.peer_id,
                inputs: local_inputs,
            }),
            Packet::StateChecksum { frame } => Some(ClientEvent::ChecksumRequest { frame }),
            Packet::Ping(nonce) => {
                let pong = Packet::Pong(nonce);
                if let Ok(bytes) = serialize_packet(&pong) {
                    self.transport.send_to(&bytes, self.server_addr).ok();
                }
                None
            }
            Packet::Pong(nonce) => {
                if let Some((expected, sent_at)) = self.pending_ping {
                    if nonce == expected {
                        self.rtt_ms = sent_at.elapsed().as_secs_f64() * 1000.0;
                        self.pending_ping = None;
                    }
                }
                None
            }
            Packet::Disconnect => {
                self.state = ConnectionState::Disconnected;
                Some(ClientEvent::Disconnected {
                    reason: "server disconnected".to_string(),
                })
            }
            Packet::Kick { reason } => {
                self.state = ConnectionState::Disconnected;
                Some(ClientEvent::Disconnected { reason })
            }
            Packet::JoinRequest { .. } | Packet::ChecksumResponse { .. } => None,
        }
    }

    pub fn state(&self) -> ConnectionState {
        self.state.clone()
    }

    pub fn rtt_ms(&self) -> f64 {
        self.rtt_ms
    }

    pub fn disconnect(&mut self) {
        let packet = Packet::Disconnect;
        if let Ok(bytes) = serialize_packet(&packet) {
            self.transport.send_to(&bytes, self.server_addr).ok();
        }
        self.state = ConnectionState::Disconnected;
    }

    #[cfg(test)]
    pub fn new_test(server_addr: SocketAddr, player_name: &str) -> Result<Self, NetError> {
        let transport = UdpTransport::bind(if server_addr.is_ipv4() {
            ([0, 0, 0, 0], 0).into()
        } else {
            ([0, 0, 0, 0, 0, 0, 0, 0], 0).into()
        })?;
        Ok(Self {
            transport,
            server_addr,
            state: ConnectionState::Connecting,
            peer_id: 0,
            session_id: 0,
            player_name: player_name.to_string(),
            last_heard: Instant::now(),
            rtt_ms: 0.0,
            pending_ping: None,
            local_frame: 0,
        })
    }

    #[cfg(test)]
    pub fn handle_test_packet(&mut self, packet: Packet) -> Option<ClientEvent> {
        self.handle_packet(packet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;

    fn test_session() -> ClientSession {
        let addr: SocketAddr = "127.0.0.1:9999".parse().unwrap();
        ClientSession::new_test(addr, "TestPlayer").unwrap()
    }

    #[test]
    fn test_initial_state_is_connecting() {
        let session = test_session();
        assert_eq!(session.state(), ConnectionState::Connecting);
    }

    #[test]
    fn test_join_accept_transitions_to_connected() {
        let mut session = test_session();
        let event = session.handle_test_packet(Packet::JoinAccept {
            peer_id: 5,
            session_id: 100,
            server_tick_rate: 60,
        });
        assert!(event.is_some());
        match event.unwrap() {
            ClientEvent::Connected {
                peer_id,
                session_id,
            } => {
                assert_eq!(peer_id, 5);
                assert_eq!(session_id, 100);
            }
            _ => panic!("expected Connected event"),
        }
        assert_eq!(session.state(), ConnectionState::Connected);
    }

    #[test]
    fn test_input_frame_produces_received_event() {
        let mut session = test_session();
        let event = session.handle_test_packet(Packet::InputFrame {
            frame: 42,
            local_inputs: PlayerInput {
                buttons: 0b0011,
                analog_x: 0.7,
                analog_y: -0.1,
            },
        });
        assert!(event.is_some());
        match event.unwrap() {
            ClientEvent::ReceivedInputs { frame, .. } => {
                assert_eq!(frame, 42);
            }
            _ => panic!("expected ReceivedInputs event"),
        }
    }

    #[test]
    fn test_ping_sends_pong_with_same_nonce() {
        let mut session = test_session();
        session.pending_ping = Some((42, Instant::now()));
        let event = session.handle_test_packet(Packet::Pong(42));
        assert!(event.is_none());
        assert!(session.rtt_ms() > 0.0);
        assert!(session.pending_ping.is_none());
    }

    #[test]
    fn test_pong_with_wrong_nonce_ignored() {
        let mut session = test_session();
        session.pending_ping = Some((42, Instant::now()));
        let event = session.handle_test_packet(Packet::Pong(99));
        assert!(event.is_none());
        assert_eq!(session.rtt_ms(), 0.0);
        assert!(session.pending_ping.is_some());
    }

    #[test]
    fn test_disconnect_transitions_to_disconnected() {
        let mut session = test_session();
        session.state = ConnectionState::Connected;
        let event = session.handle_test_packet(Packet::Disconnect);
        assert!(event.is_some());
        match event.unwrap() {
            ClientEvent::Disconnected { reason } => {
                assert_eq!(reason, "server disconnected");
            }
            _ => panic!("expected Disconnected event"),
        }
        assert_eq!(session.state(), ConnectionState::Disconnected);
    }

    #[test]
    fn test_kick_transitions_to_disconnected_with_reason() {
        let mut session = test_session();
        session.state = ConnectionState::Connected;
        let event = session.handle_test_packet(Packet::Kick {
            reason: "banned".to_string(),
        });
        assert!(event.is_some());
        match event.unwrap() {
            ClientEvent::Disconnected { reason } => {
                assert_eq!(reason, "banned");
            }
            _ => panic!("expected Disconnected event"),
        }
        assert_eq!(session.state(), ConnectionState::Disconnected);
    }

    #[test]
    fn test_send_inputs_does_nothing_when_disconnected() {
        let mut session = test_session();
        session.state = ConnectionState::Disconnected;
        // Should not panic and not send
        session.send_inputs(
            1,
            PlayerInput {
                buttons: 0,
                analog_x: 0.0,
                analog_y: 0.0,
            },
        );
        assert_eq!(session.state(), ConnectionState::Disconnected);
    }

    #[test]
    fn test_checksum_request_produces_event() {
        let mut session = test_session();
        let event = session.handle_test_packet(Packet::StateChecksum { frame: 77 });
        assert!(event.is_some());
        match event.unwrap() {
            ClientEvent::ChecksumRequest { frame } => {
                assert_eq!(frame, 77);
            }
            _ => panic!("expected ChecksumRequest event"),
        }
    }

    #[test]
    fn test_handle_bogus_packets_does_not_panic() {
        let mut session = test_session();
        let packets = vec![
            Packet::JoinRequest {
                player_name: "x".into(),
                version: "1".into(),
            },
            Packet::ChecksumResponse {
                frame: 0,
                checksum: 0,
            },
        ];
        for p in packets {
            let event = session.handle_test_packet(p);
            assert!(event.is_none());
        }
    }

    #[test]
    fn test_disconnect_sends_packet_and_transitions() {
        let mut session = test_session();
        session.state = ConnectionState::Connected;
        session.disconnect();
        assert_eq!(session.state(), ConnectionState::Disconnected);
    }
}
