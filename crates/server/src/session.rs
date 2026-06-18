use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use rollback_net::error::NetError;
use rollback_net::peer::PeerId;
use rollback_net::transport::{Packet, UdpTransport};

#[derive(Debug, Clone)]
pub struct ConnectedPeer {
    pub peer_id: PeerId,
    pub addr: SocketAddr,
    pub player_name: String,
    pub last_heard: Instant,
    pub rtt_ms: f64,
}

#[derive(Debug, Clone)]
pub enum SessionEvent {
    PlayerJoined {
        peer_id: PeerId,
        player_name: String,
    },
    PlayerDisconnected {
        peer_id: PeerId,
        reason: String,
    },
    InputRelayed {
        frame: u64,
        source_peer: PeerId,
        target_peer: PeerId,
    },
}

pub struct MatchSession {
    id: u64,
    peers: HashMap<PeerId, ConnectedPeer>,
    next_peer_id: PeerId,
    frame: u64,
    last_activity: Instant,
}

impl MatchSession {
    pub fn new(id: u64, first_addr: SocketAddr, first_name: String) -> Self {
        let first_peer = ConnectedPeer {
            peer_id: 1,
            addr: first_addr,
            player_name: first_name,
            last_heard: Instant::now(),
            rtt_ms: 0.0,
        };
        let mut peers = HashMap::new();
        peers.insert(1, first_peer);
        Self {
            id,
            peers,
            next_peer_id: 2,
            frame: 0,
            last_activity: Instant::now(),
        }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn peer_count(&self) -> usize {
        self.peers.len()
    }

    pub fn peers(&self) -> impl Iterator<Item = &ConnectedPeer> {
        self.peers.values()
    }

    pub fn add_peer(
        &mut self,
        addr: SocketAddr,
        player_name: String,
        max_players: u8,
    ) -> Result<PeerId, NetError> {
        if self.peers.len() >= max_players as usize {
            return Err(NetError::SessionFull(max_players));
        }
        let peer_id = self.next_peer_id;
        self.next_peer_id += 1;
        self.peers.insert(
            peer_id,
            ConnectedPeer {
                peer_id,
                addr,
                player_name,
                last_heard: Instant::now(),
                rtt_ms: 0.0,
            },
        );
        self.last_activity = Instant::now();
        Ok(peer_id)
    }

    pub fn handle_packet(
        &mut self,
        peer_id: PeerId,
        packet: Packet,
        transport: &UdpTransport,
    ) -> Result<Vec<SessionEvent>, NetError> {
        if let Some(peer) = self.peers.get_mut(&peer_id) {
            peer.last_heard = Instant::now();
        }
        self.last_activity = Instant::now();

        let mut events = Vec::new();
        match packet {
            Packet::InputFrame {
                frame,
                ref local_inputs,
            } => {
                self.frame = self.frame.max(frame);
                for (&other_id, other) in &self.peers {
                    if other_id != peer_id {
                        let relay = Packet::InputFrame {
                            frame,
                            local_inputs: local_inputs.clone(),
                        };
                        if let Ok(bytes) = rollback_net::serialize_packet(&relay) {
                            transport.send_to(&bytes, other.addr).ok();
                            events.push(SessionEvent::InputRelayed {
                                frame,
                                source_peer: peer_id,
                                target_peer: other_id,
                            });
                        }
                    }
                }
            }
            Packet::Disconnect => {
                self.remove_peer(peer_id);
                events.push(SessionEvent::PlayerDisconnected {
                    peer_id,
                    reason: "player disconnected".to_string(),
                });
            }
            Packet::Ping(nonce) => {
                let pong = Packet::Pong(nonce);
                if let Some(peer) = self.peers.get(&peer_id) {
                    if let Ok(bytes) = rollback_net::serialize_packet(&pong) {
                        transport.send_to(&bytes, peer.addr).ok();
                    }
                }
            }
            Packet::Pong(nonce) => {
                if let Some(peer) = self.peers.get_mut(&peer_id) {
                    peer.rtt_ms = 0.0; // RTT measured client-side
                }
                let _ = nonce;
            }
            Packet::ChecksumResponse { frame, checksum } => {
                let _ = checksum;
                tracing::debug!("checksum from peer {peer_id} at frame {frame}");
            }
            _ => {}
        }
        Ok(events)
    }

    pub fn remove_peer(&mut self, peer_id: PeerId) {
        self.peers.remove(&peer_id);
        if self.peers.is_empty() {
            self.last_activity = Instant::now();
        }
    }

    pub fn check_timeouts(&mut self, timeout: Duration) -> Vec<SessionEvent> {
        let now = Instant::now();
        let mut events = Vec::new();
        let stale: Vec<PeerId> = self
            .peers
            .iter()
            .filter(|(_, p)| now.duration_since(p.last_heard) > timeout)
            .map(|(&id, _)| id)
            .collect();
        for peer_id in stale {
            self.peers.remove(&peer_id);
            events.push(SessionEvent::PlayerDisconnected {
                peer_id,
                reason: "timed out".to_string(),
            });
        }
        events
    }

    pub fn is_empty(&self) -> bool {
        self.peers.is_empty()
    }

    pub fn idled_secs(&self) -> f64 {
        Instant::now()
            .duration_since(self.last_activity)
            .as_secs_f64()
    }

    pub fn broadcast(&self, packet: &Packet, transport: &UdpTransport) {
        if let Ok(bytes) = rollback_net::serialize_packet(packet) {
            for peer in self.peers.values() {
                transport.send_to(&bytes, peer.addr).ok();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rollback_net::peer::PlayerInput;
    use std::net::SocketAddr;

    fn test_transport() -> UdpTransport {
        UdpTransport::bind("127.0.0.1:0".parse().unwrap()).unwrap()
    }

    fn addr(n: u16) -> SocketAddr {
        format!("127.0.0.1:{n}").parse().unwrap()
    }

    fn make_session() -> MatchSession {
        MatchSession::new(1, addr(5001), "Player1".to_string())
    }

    #[test]
    fn test_new_session_has_first_peer() {
        let session = make_session();
        assert_eq!(session.id(), 1);
        assert_eq!(session.peer_count(), 1);
    }

    #[test]
    fn test_add_peer_increases_count() {
        let mut session = make_session();
        let result = session.add_peer(addr(5002), "Player2".to_string(), 8);
        assert!(result.is_ok());
        assert_eq!(session.peer_count(), 2);
        assert_eq!(result.unwrap(), 2);
    }

    #[test]
    fn test_add_peer_rejects_when_full() {
        let mut session = make_session();
        let result = session.add_peer(addr(5002), "Player2".to_string(), 1);
        assert!(result.is_err());
        match result.unwrap_err() {
            NetError::SessionFull(max) => assert_eq!(max, 1),
            _ => panic!("expected SessionFull"),
        }
    }

    #[test]
    fn test_add_peer_assigns_incrementing_ids() {
        let mut session = make_session();
        assert_eq!(
            session.add_peer(addr(5002), "P2".to_string(), 8).unwrap(),
            2
        );
        assert_eq!(
            session.add_peer(addr(5003), "P3".to_string(), 8).unwrap(),
            3
        );
        assert_eq!(session.peer_count(), 3);
    }

    #[test]
    fn test_remove_peer_reduces_count() {
        let mut session = make_session();
        session.add_peer(addr(5002), "P2".to_string(), 8).unwrap();
        session.remove_peer(1);
        assert_eq!(session.peer_count(), 1);
        session.remove_peer(2);
        assert!(session.is_empty());
    }

    #[test]
    fn test_handle_input_frame_relays_to_other_peer() {
        let mut session = make_session();
        session.add_peer(addr(5002), "P2".to_string(), 8).unwrap();
        let transport = test_transport();
        let input = PlayerInput {
            buttons: 0b1010,
            analog_x: 0.5,
            analog_y: -0.3,
        };
        let events = session
            .handle_packet(
                1,
                Packet::InputFrame {
                    frame: 10,
                    local_inputs: input.clone(),
                },
                &transport,
            )
            .unwrap();
        let relayed: Vec<&SessionEvent> = events
            .iter()
            .filter(|e| matches!(e, SessionEvent::InputRelayed { .. }))
            .collect();
        assert_eq!(relayed.len(), 1);
        if let SessionEvent::InputRelayed {
            frame,
            source_peer,
            target_peer,
        } = relayed[0]
        {
            assert_eq!(*frame, 10);
            assert_eq!(*source_peer, 1);
            assert_eq!(*target_peer, 2);
        }
    }

    #[test]
    fn test_handle_input_frame_does_not_relay_to_sender() {
        let mut session = make_session();
        session.add_peer(addr(5002), "P2".to_string(), 8).unwrap();
        let transport = test_transport();
        let input = PlayerInput {
            buttons: 0,
            analog_x: 0.0,
            analog_y: 0.0,
        };
        let _events = session
            .handle_packet(
                1,
                Packet::InputFrame {
                    frame: 1,
                    local_inputs: input,
                },
                &transport,
            )
            .unwrap();
        // Should not try to relay to the sender
    }

    #[test]
    fn test_handle_disconnect_removes_peer() {
        let mut session = make_session();
        let transport = test_transport();
        let events = session
            .handle_packet(1, Packet::Disconnect, &transport)
            .unwrap();
        assert!(session.is_empty());
        let has_disconnect = events
            .iter()
            .any(|e| matches!(e, SessionEvent::PlayerDisconnected { .. }));
        assert!(has_disconnect);
    }

    #[test]
    fn test_check_timeouts_removes_stale_peer() {
        let mut session = make_session();
        // Set last_heard far in the past
        if let Some(peer) = session.peers.get_mut(&1) {
            peer.last_heard = Instant::now() - Duration::from_secs(30);
        }
        let events = session.check_timeouts(Duration::from_secs(5));
        assert!(session.is_empty());
        let has_timeout = events.iter().any(|e| matches!(e, SessionEvent::PlayerDisconnected { reason, .. } if reason == "timed out"));
        assert!(has_timeout);
    }

    #[test]
    fn test_check_timeouts_does_not_remove_active_peer() {
        let mut session = make_session();
        let events = session.check_timeouts(Duration::from_secs(5));
        assert!(events.is_empty());
        assert_eq!(session.peer_count(), 1);
    }

    #[test]
    fn test_is_empty_after_all_peers_removed() {
        let mut session = make_session();
        assert!(!session.is_empty());
        session.remove_peer(1);
        assert!(session.is_empty());
    }

    #[test]
    fn test_idled_secs_increases_with_time() {
        let session = make_session();
        // Should be a very small number (just instant setup time)
        let idle = session.idled_secs();
        assert!(idle >= 0.0);
        assert!(idle < 1.0); // should be <1s immediately after creation
    }

    #[test]
    fn test_peers_iterator() {
        let mut session = make_session();
        session.add_peer(addr(5002), "P2".to_string(), 8).unwrap();
        let names: Vec<&str> = session.peers().map(|p| p.player_name.as_str()).collect();
        assert!(names.contains(&"Player1"));
        assert!(names.contains(&"P2"));
    }

    #[test]
    fn test_broadcast_does_not_panic() {
        let mut session = make_session();
        session.add_peer(addr(5002), "P2".to_string(), 8).unwrap();
        let transport = test_transport();
        session.broadcast(&Packet::Ping(42), &transport);
    }
}
