# Data Model: Network Transport Layer

Extends the [unified data model](../000-master-roadmap/data-model.md) with transport-specific types.

## Packet Protocol

All packets are serialized via serde + bincode over UDP.

```rust
#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum Packet {
    /// Client → Server: join request
    JoinRequest {
        player_name: String,
        version: String,
    },
    /// Server → Client: join accepted
    JoinAccept {
        peer_id: PeerId,
        session_id: u64,
        server_tick_rate: u32,
    },
    /// Client → Server → All peers: per-frame inputs
    InputFrame {
        frame: u64,
        local_inputs: PlayerInput,
    },
    /// Server → Client: request checksum for desync detection
    StateChecksum {
        frame: u64,
    },
    /// Client → Server: checksum response
    ChecksumResponse {
        frame: u64,
        checksum: u64,
    },
    /// Bidirectional: latency measurement
    Ping(u64),
    /// Bidirectional: latency response
    Pong(u64),
    /// Client → Server: graceful disconnect
    Disconnect,
    /// Server → Client: you were kicked/session ended
    Kick { reason: String },
}
```

## Connection State Machine

```
                    send JoinRequest
Disconnected ──────────────────────────► Connecting
                                            │
                                    recv JoinAccept
                                            │
                                            ▼
                                        Connected
                                            │
                                    session starts
                                            │
                                            ▼
                                        InGame
                                            │
                              disconnect / timeout
                                            ▼
                                      Disconnected
```

## Server Model

```rust
pub struct ServerConfig {
    pub bind_addr: SocketAddr,
    pub max_players_per_session: u8,
    pub max_sessions: u8,
    pub require_version: String,
    pub disconnect_timeout_secs: u64,
}

pub struct GameServer {
    config: ServerConfig,
    transport: UdpTransport,
    sessions: Vec<MatchSession>,
}

pub struct MatchSession {
    id: u64,
    peers: Vec<ConnectedPeer>,
    frame: u64,
    last_activity: Instant,
}

pub struct ConnectedPeer {
    peer_id: PeerId,
    addr: SocketAddr,
    player_name: String,
    last_heard: Instant,
    rtt_ms: f64,
}

pub enum ServerEvent {
    PlayerJoined { session_id: u64, peer_id: PeerId, player_name: String },
    PlayerDisconnected { session_id: u64, peer_id: PeerId },
    SessionCreated { session_id: u64, peer_count: u8 },
    SessionClosed { session_id: u64 },
}
```

## Client Model

```rust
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
}

pub enum ConnectionState {
    Disconnected,
    Connecting { started_at: Instant },
    Connected { peer_id: PeerId, session_id: u64 },
    InGame { peer_id: PeerId, session_id: u64, frame: u64 },
}

pub enum ClientEvent {
    Connected { peer_id: PeerId, session_id: u64 },
    ReceivedInputs { frame: u64, source_peer: PeerId, inputs: PlayerInput },
    ChecksumRequest { frame: u64 },
    Disconnected { reason: String },
}
```

## Transport Trait

```rust
pub trait Transport: Send + Sync {
    fn send_to(&mut self, data: &[u8], addr: SocketAddr) -> Result<(), NetError>;
    fn recv_from(&mut self, buf: &mut [u8]) -> Result<(usize, SocketAddr), NetError>;
    fn local_addr(&self) -> Result<SocketAddr, NetError>;
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> Result<(), NetError>;
}
```

## Key Relationships

```
GameServer ──[has]──► 0..* MatchSession ──[has]──► 0..N ConnectedPeer
ClientSession ──[wraps]──► UdpTransport
Packet ──[serialized via]──► bincode ──[sent over]──► UDP
ClientSession ──[produces]──► ClientEvent ──[consumed by]──► engine-core main loop
GameServer ──[produces]──► ServerEvent ──[logged/handled]──► server main loop
```

## Validation Rules

- Packet version strings MUST match between client and server (semver-compatible)
- Frame numbers MUST be monotonically increasing from each client
- Peers MUST send at least one packet per disconnect_timeout to avoid timeout
- Ping/Pong sequences MUST be tagged with the same nonce for RTT calculation
- Session IDs MUST be unique per server instance
