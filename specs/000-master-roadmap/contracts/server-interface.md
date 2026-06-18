# Server Interface (server crate)

**Last updated**: 2026-06-18 — New, part of [004-network-transport](../../004-network-transport/spec.md)

## Public API Surface

```rust
/// Configuration for a dedicated game server.
pub struct ServerConfig {
    pub bind_addr: SocketAddr,
    pub max_players_per_session: u8,
    pub max_sessions: u8,
    pub require_version: String,
    pub disconnect_timeout_secs: u64,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind_addr: SocketAddr::from(([0, 0, 0, 0], 8765)),
            max_players_per_session: 8,
            max_sessions: 4,
            require_version: env!("CARGO_PKG_VERSION").to_string(),
            disconnect_timeout_secs: 10,
        }
    }
}

/// The main game server. Manages UDP transport and match sessions.
pub struct GameServer { /* private */ }

impl GameServer {
    /// Create a new server with the given config (transport not yet bound).
    pub fn new(config: ServerConfig) -> Self;

    /// Bind to the configured address and start listening.
    pub fn listen(&mut self) -> Result<(), ServerError>;

    /// Process one tick: read incoming packets, update sessions, emit events.
    pub fn poll(&mut self) -> Vec<ServerEvent>;

    /// Gracefully shut down: disconnect all sessions.
    pub fn shutdown(&mut self);

    /// Get current server statistics.
    pub fn stats(&self) -> ServerStats;
}

pub struct ServerStats {
    pub active_sessions: u8,
    pub total_players: u8,
    pub bytes_sent: u64,
    pub bytes_received: u64,
}

/// Events emitted by the server during poll().
pub enum ServerEvent {
    PlayerJoined { session_id: u64, peer_id: PeerId, player_name: String },
    PlayerDisconnected { session_id: u64, peer_id: PeerId, reason: String },
    SessionCreated { session_id: u64, peer_count: u8 },
    SessionClosed { session_id: u64, reason: String },
    PacketReceived { session_id: u64, peer_id: PeerId, packet_type: &'static str },
}

/// A single match session containing connected peers.
pub struct MatchSession { /* private */ }

impl MatchSession {
    /// Create a new session starting with one peer.
    pub fn new(id: u64, first_peer: ConnectedPeer) -> Self;

    /// Add a peer to this session.
    pub fn add_peer(&mut self, peer: ConnectedPeer) -> Result<(), ServerError>;

    /// Remove a peer (disconnected or kicked).
    pub fn remove_peer(&mut self, peer_id: PeerId);

    /// Process a packet from a peer. Returns events (e.g. relayed packets).
    pub fn handle_packet(&mut self, peer_id: PeerId, packet: Packet) -> Vec<ServerEvent>;

    /// Check for stale peers and disconnect them.
    pub fn check_timeouts(&mut self, now: Instant, timeout: Duration) -> Vec<ServerEvent>;

    /// True if this session has no peers left.
    pub fn is_empty(&self) -> bool;
}

pub struct ConnectedPeer {
    pub peer_id: PeerId,
    pub addr: SocketAddr,
    pub player_name: String,
    pub last_heard: Instant,
    pub rtt_ms: f64,
}
```

## Error Types

```rust
#[derive(Error, Debug)]
pub enum ServerError {
    #[error("bind failed: {0}")]
    BindFailed(String),
    #[error("session full (max {0} players)")]
    SessionFull(u8),
    #[error("peer {0} not found in session {1}")]
    PeerNotFoundInSession(PeerId, u64),
    #[error("max sessions ({0}) reached")]
    MaxSessionsReached(u8),
    #[error("transport error: {0}")]
    TransportError(#[from] NetError),
}
```
