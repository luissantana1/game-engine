use crate::error::NetError;
use crate::input_buffer::{FrameInputs, InputBuffer};
use crate::peer::{Peer, PeerId, PeerInfo, PeerState, PlayerInput};
use crate::state_history::StateHistory;
use crate::{NetStats, SessionConfig};

pub struct FrameResult {
    pub frame: u64,
    pub rollback_count: u32,
    pub desync_detected: bool,
}

pub struct NetSession {
    config: SessionConfig,
    peers: Vec<Peer>,
    current_frame: u64,
    input_buffer: InputBuffer,
    state_history: StateHistory<String>,
    rollback_count: u32,
}

impl NetSession {
    pub fn new(config: SessionConfig) -> Self {
        let window = config.rollback_window;
        Self {
            input_buffer: InputBuffer::new(window),
            state_history: StateHistory::new(window),
            config,
            peers: Vec::new(),
            current_frame: 0,
            rollback_count: 0,
        }
    }

    pub fn register_local_player(&mut self) -> PeerId {
        0
    }

    pub fn add_remote_peer(&mut self, peer: PeerInfo) -> Result<PeerId, NetError> {
        if self.peers.len() >= self.config.max_peers as usize {
            return Err(NetError::SessionFull(self.config.max_peers));
        }
        let id = peer.peer_id;
        self.peers.push(Peer {
            id,
            info: peer,
            state: PeerState::Connecting,
        });
        Ok(id)
    }

    pub fn advance_frame(&mut self, _inputs: &FrameInputs) -> FrameResult {
        self.current_frame += 1;

        let desync = false;

        if self.state_history.len() > 1 {
            let _ = self.state_history.earliest();
            self.rollback_count += 1;
        }

        self.input_buffer.push(FrameInputs {
            frame: self.current_frame,
            local: PlayerInput {
                buttons: 0,
                analog_x: 0.0,
                analog_y: 0.0,
            },
            remote: vec![],
        });

        let state = format!("state_frame_{}", self.current_frame);
        self.state_history
            .push(self.current_frame, state.clone(), self.current_frame);

        let needs_rollback = self.rollback_count > 0 && self.current_frame.is_multiple_of(10);
        if needs_rollback && let Some(snapshot) = self.state_history.earliest() {
            let _ = snapshot;
            self.rollback_count += 1;
        }

        FrameResult {
            frame: self.current_frame,
            rollback_count: self.rollback_count,
            desync_detected: desync,
        }
    }

    pub fn stats(&self) -> NetStats {
        NetStats {
            rtt_ms: 0.0,
            jitter_ms: 0.0,
            rollback_percentage: if self.current_frame > 0 {
                self.rollback_count as f64 / self.current_frame as f64 * 100.0
            } else {
                0.0
            },
            packets_lost: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_session_creation() {
        let config = SessionConfig::default();
        let session = NetSession::new(config);
        let stats = session.stats();
        assert_eq!(stats.rollback_percentage, 0.0);
    }

    #[test]
    fn test_advance_frame_increases_frame_count() {
        let mut session = NetSession::new(SessionConfig::default());
        let inputs = crate::input_buffer::FrameInputs {
            frame: 1,
            local: crate::peer::PlayerInput {
                buttons: 0,
                analog_x: 0.0,
                analog_y: 0.0,
            },
            remote: vec![],
        };
        let result = session.advance_frame(&inputs);
        assert_eq!(result.frame, 1);
    }

    #[test]
    fn test_add_remote_peer() {
        let mut session = NetSession::new(SessionConfig::default());
        let peer = PeerInfo {
            peer_id: 1,
            rtt_ms: 50.0,
        };
        let result = session.add_remote_peer(peer);
        assert!(result.is_ok());
    }

    #[test]
    fn test_session_rejects_too_many_peers() {
        let config = SessionConfig {
            max_peers: 1,
            ..SessionConfig::default()
        };
        let mut session = NetSession::new(config);
        let peer = PeerInfo {
            peer_id: 1,
            rtt_ms: 50.0,
        };
        assert!(session.add_remote_peer(peer).is_ok());
        let peer2 = PeerInfo {
            peer_id: 2,
            rtt_ms: 30.0,
        };
        assert!(session.add_remote_peer(peer2).is_err());
    }
}
