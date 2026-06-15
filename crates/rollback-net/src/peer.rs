pub type PeerId = u8;

#[derive(Debug, Clone)]
pub struct PlayerInput {
    pub buttons: u32,
    pub analog_x: f32,
    pub analog_y: f32,
}

#[derive(Debug, Clone)]
pub struct PeerInfo {
    pub peer_id: PeerId,
    pub rtt_ms: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PeerState {
    Disconnected,
    Connecting,
    Syncing,
    InGame,
}

#[derive(Debug)]
pub struct Peer {
    pub id: PeerId,
    pub info: PeerInfo,
    pub state: PeerState,
}
