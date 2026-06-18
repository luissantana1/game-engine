pub mod checksum;
pub mod client;
pub mod error;
pub mod ggrs_session;
pub mod input;
pub mod input_buffer;
pub mod peer;
pub mod registry;
pub mod rollback;
pub mod schedule;
pub mod simulation;
pub mod state_history;
pub mod transport;

pub use client::{ClientEvent, ClientSession, ConnectionState};
pub use error::NetError;
pub use input::*;
pub use input_buffer::FrameInputs;
pub use peer::{PeerId, PeerInfo, PeerState, PlayerInput};
pub use simulation::{
    DesyncDetection, FrameResult, GameSession, GgrsEvent, PlayerType, SessionBuilder,
};
pub use transport::{Packet, Transport, UdpTransport, deserialize_packet, serialize_packet};

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub max_peers: u8,
    pub rollback_window: u32,
    pub input_delay: u32,
    pub sync_test_interval: u32,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            max_peers: 8,
            rollback_window: 8,
            input_delay: 2,
            sync_test_interval: 60,
        }
    }
}

pub struct NetStats {
    pub rtt_ms: f64,
    pub jitter_ms: f64,
    pub rollback_percentage: f64,
    pub packets_lost: u64,
}
