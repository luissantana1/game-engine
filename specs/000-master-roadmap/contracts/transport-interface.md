# Transport Interface (rollback-net crate)

**Last updated**: 2026-06-18 — New, part of [004-network-transport](../../004-network-transport/spec.md)

## Public API Surface

```rust
/// Abstract transport: any reliable/unreliable socket implementation.
pub trait Transport: Send + Sync {
    /// Send bytes to a specific address.
    fn send_to(&mut self, data: &[u8], addr: SocketAddr) -> Result<(), NetError>;

    /// Receive bytes and sender address (blocking with timeout).
    fn recv_from(&mut self, buf: &mut [u8]) -> Result<(usize, SocketAddr), NetError>;

    /// Local socket address.
    fn local_addr(&self) -> Result<SocketAddr, NetError>;

    /// Set read timeout (None = blocking indefinitely).
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> Result<(), NetError>;
}

/// Native UDP implementation of Transport.
pub struct UdpTransport { /* private: std::net::UdpSocket */ }

impl UdpTransport {
    /// Bind to a local address.
    pub fn bind(addr: SocketAddr) -> Result<Self, NetError>;
}

impl Transport for UdpTransport { /* delegates to UdpSocket */ }

/// Serialize a Packet to bytes via bincode.
pub fn serialize_packet(packet: &Packet) -> Result<Vec<u8>, NetError>;

/// Deserialize bytes to a Packet via bincode.
pub fn deserialize_packet(data: &[u8]) -> Result<Packet, NetError>;
```

## Packet Protocol

```rust
#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum Packet {
    JoinRequest { player_name: String, version: String },
    JoinAccept { peer_id: PeerId, session_id: u64, server_tick_rate: u32 },
    InputFrame { frame: u64, local_inputs: PlayerInput },
    StateChecksum { frame: u64 },
    ChecksumResponse { frame: u64, checksum: u64 },
    Ping(u64),
    Pong(u64),
    Disconnect,
    Kick { reason: String },
}
```

## Determinism & Reliability

- UDP is inherently unreliable; packet loss is detected via missing frame numbers at the application layer
- No automatic retransmission (rollback handles missing frames by waiting or predicting)
- `send_to` SHOULD NOT block for more than 1ms
- `recv_from` SHOULD support configurable timeouts for non-blocking poll loops
- Packet serialization MUST be deterministic (same struct → same bytes on all platforms)
