# Client Networking Interface (engine-core crate)

**Last updated**: 2026-06-18 — New, part of [004-network-transport](../../004-network-transport/spec.md)

## Public API Surface

```rust
/// High-level client networking integration for the main loop.
pub struct NetClient { /* private */ }

impl NetClient {
    /// Connect to a game server.
    pub fn connect(server_addr: SocketAddr, player_name: &str) -> Result<Self, NetError>;

    /// Send local player inputs for the current frame.
    pub fn send_inputs(&mut self, frame: u64, local: PlayerInput);

    /// Poll for incoming events from the server.
    pub fn poll_events(&mut self) -> Vec<ClientEvent>;

    /// Current round-trip time estimate in milliseconds.
    pub fn rtt_ms(&self) -> f64;

    /// Current connection state.
    pub fn state(&self) -> ConnectionState;

    /// Gracefully disconnect.
    pub fn disconnect(&mut self);
}

/// Events produced by the client net module.
pub enum ClientEvent {
    /// Successfully connected to server.
    Connected { peer_id: PeerId, session_id: u64 },
    /// Received remote inputs for a specific frame.
    ReceivedInputs { frame: u64, source_peer: PeerId, inputs: PlayerInput },
    /// Server is requesting a checksum for desync detection.
    ChecksumRequest { frame: u64 },
    /// Server sent our peer ID and session is starting.
    SessionStarted { session_id: u64, peer_id: PeerId },
    /// Disconnected (server closed, timeout, or explicit).
    Disconnected { reason: String },
}

/// Connection state exposed for UI/status display.
#[derive(Debug, Clone, PartialEq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected,
    InGame,
}
```

## Integration Points

The `NetClient` is integrated into `engine-core/src/main.rs` as follows:

```rust
// During resume/startup:
let net_client = NetClient::connect("127.0.0.1:8765", "Player1").unwrap();

// During RedrawRequested / frame update:
net_client.send_inputs(current_frame, local_input);

for event in net_client.poll_events() {
    match event {
        ClientEvent::ReceivedInputs { frame, source_peer, inputs } => {
            // Feed into rollback simulation
        }
        ClientEvent::Disconnected { reason } => {
            // Show disconnect notification
        }
        // ... other events
    }
}
```

## Constraints

- `send_inputs` MUST be called once per frame (at 60 Hz) to maintain connection health
- `poll_events` SHOULD be called once per frame, preferably at the start of the frame loop
- The transport socket MUST be non-blocking (or have a short timeout) to avoid blocking the main thread
- All network operations run on the main thread (no background threads in v1)
