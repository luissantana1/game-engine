pub mod error;
pub mod peer;
pub mod input_buffer;
pub mod state_history;
pub mod simulation;

pub use error::NetError;
pub use peer::{PeerId, PeerInfo, PeerState};
pub use input_buffer::FrameInputs;
pub use simulation::NetSession;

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
