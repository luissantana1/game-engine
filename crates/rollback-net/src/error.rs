use thiserror::Error;

#[derive(Error, Debug)]
pub enum NetError {
    #[error("peer {0} not found")]
    PeerNotFound(u8),
    #[error("connection failed: {0}")]
    ConnectionFailed(String),
    #[error("session full (max {0} peers)")]
    SessionFull(u8),
    #[error("desync detected at frame {0}")]
    DesyncDetected(u64),
}
