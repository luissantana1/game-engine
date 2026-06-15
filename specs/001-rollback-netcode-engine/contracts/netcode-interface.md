# Netcode Interface (rollback-net crate)

## Public API Surface

```rust
/// Create a new netcode session.
pub fn create_session(config: SessionConfig) -> NetSession;

/// Register a local player with their input source.
pub fn register_local_player(&mut self, player_id: PlayerId) -> LocalPlayerHandle;

/// Register a remote peer for a networked session.
pub fn add_remote_peer(&mut self, peer: PeerInfo) -> Result<PeerId, NetError>;

/// Advance the simulation by one frame with local inputs.
pub fn advance_frame(&mut self, inputs: &FrameInputs) -> FrameResult;

/// Get the confirmed (corrected) game state after rollback processing.
pub fn confirmed_state(&self) -> &GameState;

/// Save a full state snapshot for rollback.
pub fn save_state(&mut self) -> StateHandle;

/// Load a previously saved state snapshot (rollback).
pub fn load_state(&mut self, handle: &StateHandle);

/// Query rollback statistics for debugging.
pub fn stats(&self) -> NetStats;
```

## Key Types

```rust
pub struct SessionConfig {
    pub max_peers: u8,
    pub rollback_window: u32,     // frames of history kept
    pub input_delay: u32,         // frames of delay before local input
    pub sync_test_interval: u32,  // frames between checksum checks
}

pub struct PeerInfo {
    pub endpoint: SocketAddr,
    pub player_id: PlayerId,
}

pub struct FrameInputs {
    pub local: PlayerInput,
    pub remote: Vec<(PlayerId, PlayerInput)>,
}

pub struct FrameResult {
    pub frame: u64,
    pub rollback_count: u32,
    pub desync_detected: bool,
}

pub struct NetStats {
    pub rtt_ms: f64,
    pub jitter_ms: f64,
    pub rollback_percentage: f64,
    pub packets_lost: u64,
}
```

## Determinism Guarantee

- The `advance_frame` function MUST receive the same ordered inputs on all
  peers to produce identical game state
- State checksums are computed after each frame; mismatch triggers desync
  recovery
- The host peer's simulation is authoritative for correction
