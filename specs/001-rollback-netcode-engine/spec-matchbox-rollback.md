# Spec: Matchbox/GGRS Rollback Subsystem

**Date**: 2026-06-24
**Plan**: [plan-matchbox-rollback.md](plan-matchbox-rollback.md)
**Contract**: [contracts/matchbox-rollback-interface.md](contracts/matchbox-rollback-interface.md)
**Status**: Implemented (reconciled 2026-12-13): `GgrsGameSession` in
`crates/rollback-net/src/ggrs_session.rs`, wired in engine-core via
`--matchbox <url>`. GGRS is the only rollback implementation; the local
`GameSession` is for offline play and sync tests. Not yet covered: a
two-peer integration test (spec 001 T020).

## Overview

This spec describes the rollback netcode subsystem after the
matchbox-0.14 / ggrs-0.11 refactor. It defines the public API
surface, the state model, the event taxonomy, and the failure modes
that the subsystem must handle.

## Scope

In scope:
- `rollback-net::ggrs_session` — ggrs P2P and synctest session wrapper
- `engine-core::matchbox_session` — matchbox socket lifecycle helpers
- `engine-core::main` — matchbox command-line integration
- New: `crates/matchbox-signaling/` — matchbox signaling server binary
- Cross-cutting: error types, event types, peer state observation

Out of scope:
- Wasm browser integration — **last phase**, after native + signaling are stable
- Production signaling deployment (TLS, Docker, etc.)
- bevy_matchbox integration (we use a custom ECS, not bevy)
- Per-player input encoding (current `GgrsInput` is sufficient)

## Public API

### `rollback-net::ggrs_session`

```rust
/// Resilience policy when ggrs reports NetworkInterrupted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NetworkResilience {
    /// Immediately treat as Disconnected (strict; current default).
    Strict,
    /// Continue advancing; downgrade to Strict after a threshold of
    /// interrupted frames.
    #[default]
    Resilient,
    /// Ignore the event; advance the session locally (offline mode).
    Offline,
}

pub struct GgrsConfig;
impl Config for GgrsConfig {
    type Input = GgrsInput;
    type State = WorldSnapshot;
    type Address = PeerId;
}

pub struct GgrsGameSession { /* ... */ }

impl GgrsGameSession {
    /// Create a synctest session.
    pub fn new_synctest(
        num_players: usize,
        input_delay: usize,
        check_distance: usize,
        schedule: RollbackSchedule,
        registry: RollbackRegistry,
    ) -> Result<Self, NetError>;

    /// Create a P2P session over a matchbox channel.
    pub fn new_p2p<S>(
        socket: S,
        num_players: usize,
        input_delay: usize,
        max_prediction: usize,
        schedule: RollbackSchedule,
        registry: RollbackRegistry,
    ) -> Result<Self, NetError>
    where
        S: ggrs::NonBlockingSocket<PeerId> + 'static;

    // Observation (NEW in this refactor)
    pub fn peer_state(&self, peer: PeerId) -> Option<PeerState>;
    pub fn connected_peers(&self) -> Vec<PeerId>;
    pub fn network_resilience(&self) -> NetworkResilience;
    pub fn set_network_resilience(&mut self, r: NetworkResilience);

    // Existing API (unchanged signatures)
    pub fn world(&self) -> &World;
    pub fn world_mut(&mut self) -> &mut World;
    pub fn registry(&self) -> &RollbackRegistry;
    pub fn registry_mut(&mut self) -> &mut RollbackRegistry;
    pub fn current_frame(&self) -> u64;
    pub fn player_count(&self) -> usize;
    pub fn state(&self) -> Option<SessionState>;
    pub fn add_local_input(&mut self, player_handle: PlayerHandle, input: PlayerInput);
    pub fn poll_remote_clients(&mut self);
    pub fn advance_frame(&mut self) -> FrameResult;
}
```

### `engine-core::matchbox_session` (NEW module)

```rust
use matchbox_socket::{ChannelConfig, RtcIceServerConfig, WebRtcChannel,
    WebRtcSocket, MessageLoopFuture};

#[derive(Debug, Clone)]
pub struct MatchboxSessionConfig {
    /// Full WebRTC signaling URL, e.g. `ws://127.0.0.1:3536/room?next=2`.
    pub room_url: String,
    /// Input delay in frames (forwarded to ggrs SessionBuilder).
    pub input_delay: usize,
    /// Channel configuration (unreliable/reliable, ordering, retransmits).
    pub channel: ChannelConfig,
    /// Optional ICE servers (STUN/TURN).
    pub ice_servers: Vec<RtcIceServerConfig>,
}

impl Default for MatchboxSessionConfig { /* default: unreliable channel */ }

/// Connect to the signaling server and build a `WebRtcSocket` with the
/// configured channel options. Returns the socket, the message-loop
/// future, and the first channel. Does NOT start the ggrs session.
pub fn connect_matchbox(
    config: &MatchboxSessionConfig,
) -> Result<(WebRtcSocket, MessageLoopFuture, WebRtcChannel), MatchboxError>;

/// Spawn the message loop on the given thread pool. Returns the
/// JoinHandle (caller can drop to detach).
pub fn spawn_message_loop(
    pool: &mut futures::executor::ThreadPool,
    future: MessageLoopFuture,
) -> Result<(), MatchboxError>;
```

### `crates/matchbox-signaling` (NEW crate)

A binary that runs the matchbox signaling server. Configuration:
- Port (default 3536)
- Optional TLS cert/key
- Optional room-creation policy (static rooms vs `?next=N`)

```rust
// crates/matchbox-signaling/src/main.rs
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port: u16 = parse_env_or("MATCHBOX_PORT", 3536);
    matchbox_server::start(port)?;
    Ok(())
}
```

## State model

```
   ┌────────────────────┐
   │ WebRtcSocket        │  matchbox_socket state machine
   │ (signaling → peers) │  - Disconnected
   │                     │  - Connecting
   │                     │  - Connected (1+ peers)
   │                     │  - Failed
   └─────────┬───────────┘
             │ .take_channel(0)
             ▼
   ┌────────────────────┐
   │ ggrs P2P session    │  ggrs state machine
   │ (saving/loading     │  - Synchronizing
   │  snapshots)         │  - Running
   │                     │  - Disconnected
   └─────────┬───────────┘
             │ GgrsRequest
             ▼
   ┌────────────────────┐
   │ RollbackSchedule    │  Game systems
   │ (FrameInputs,       │  - ReadInputs
   │  FrameMeta)         │  - Update
   │                     │  - Render
   └────────────────────┘
```

The full state machine is the **composition** of the three layers. Our
`GgrsGameSession` wraps layers 2 and 3, and exposes a unified API.
Layer 1 (the matchbox socket) was previously owned by `main.rs`; the
refactor moves it into `engine-core::matchbox_session`.

## Event taxonomy

`GgrsGameSession::advance_frame` returns `FrameResult { events, ... }`.
The events are:

| Event | Meaning | Source |
|-------|---------|--------|
| `Connected { player: u8 }` | A new peer connected (P2P only) | ggrs |
| `Disconnected { player: u8 }` | A peer dropped (P2P only) | ggrs |
| `NetworkInterrupted { player: u8 }` | Connection to a peer interrupted | ggrs |
| `NetworkResumed { player: u8 }` | Connection to a peer resumed | ggrs |
| `DesyncDetected { frame, local_checksum, remote_checksum }` | State desync between peers | ggrs |

**Bug fix**: the current `map_ggrs_event` hardcodes `player: 0` for all
events. The refactor passes through the real `player: u8` from the
ggrs event payload.

## Error types

```rust
#[derive(Debug, Error)]
pub enum MatchboxError {
    #[error("failed to load matchbox library: {0}")]
    LibraryLoad(String),
    #[error("failed to connect to signaling server: {0}")]
    SignalingConnection(String),
    #[error("channel configuration error: {0}")]
    ChannelConfig(String),
    #[error("no channels available (expected 1, got 0)")]
    NoChannels,
    #[error("signaling error: {0}")]
    Signaling(String),
    #[error("ICE configuration error: {0}")]
    IceConfig(String),
}
```

## Failure modes

| Failure | Detection | Recovery |
|---------|-----------|----------|
| Signaling server unreachable | `WebRtcSocket::new` returns error | `MatchboxError::SignalingConnection`; user can retry with a different `--matchbox` URL |
| Peer disconnects mid-session | ggrs `Disconnected` event | `NetworkResilience::Strict`: end session. `Resilient`: log + continue. `Offline`: ignore. |
| Network interruption (transient) | ggrs `NetworkInterrupted` event | `NetworkResilience::Resilient` (default): log warning, continue; downgrade to Strict after `input_delay * 4` frames |
| Desync detected (state diverges) | ggrs `DesyncDetected` event | Log error with frame + checksums; continue running (desync is usually not fatal; if it persists, the user sees increasing rollback count) |
| Message loop task panics | `futures::executor::ThreadPool` catches panic in spawned task; subsequent `socket.update_peers()` calls will fail | Log error; the application can detect this and exit gracefully |
| Wasm build fails | `cargo build --target wasm32-unknown-unknown` | Out of scope for this refactor; tracked separately |

## Dependencies

- `matchbox_socket = "0.14"` (already in workspace)
- `ggrs = "0.11"` (already in workspace)
- `matchbox_server = "0.5"` (NEW, for the signaling server binary)
- `tokio = "1"` (NEW, required by matchbox_server)
- `tracing-subscriber` (already in workspace)

## Out-of-scope (deferred to a future spec)

- **Wasm browser integration**: requires `wasm-bindgen` integration,
  browser focus handling, canvas resizing. Estimated 2-3 days of work.
  Tracked in the master roadmap as T-505 (Rustdoc) and T-507 (Benchmarks).
- **Production signaling deployment**: TLS, Docker, systemd. Out of
  scope for an in-repo binary.
- **Custom input encoding per game**: each game can define its own
  `Config` impl with a different `Input` type. Our `GgrsInput` is a
  reasonable default for 2D action games.

## Acceptance criteria

- [ ] Phase 1 — `GgrsGameSession::peer_state` and `connected_peers` work
- [ ] Phase 2 — `matchbox_session::connect_matchbox` is a reusable helper
- [ ] Phase 3 — `NetworkResilience` policy implemented and tested
- [ ] Phase 4 — `MatchboxSessionConfig` with ICE server + channel config
- [ ] Phase 5 — `cargo run --bin matchbox-signaling` starts a server on port 3536
- [ ] Phase 6 — `cargo build --target wasm32-unknown-unknown` succeeds (out of scope to fully run)
- [ ] Phase 7 — `MATCHBOX_USAGE.md` documents the local 2-instance test
- [ ] All existing 14 ggrs unit tests still pass
- [ ] 10+ new unit tests for the new functionality
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` clean
- [ ] `cargo test --workspace` 100% pass rate (excluding 2 ignored GPU tests)

## Test plan

### Phase 1 (peer state)
- `test_peer_state_synctest`: 2-player synctest, check `peer_state` returns `Some(PeerState::Connected)` after the first frame
- `test_connected_peers_synctest`: check `connected_peers` returns 2 local peer IDs
- `test_event_player_field`: synthesize a ggrs event and verify the `player` field is propagated correctly (regression test for the hardcoded-0 bug)

### Phase 2 (lifecycle helpers)
- `test_matchbox_session_config_default`: default values
- `test_matchbox_session_config_with_ice`: ICE server config preserved
- `test_matchbox_session_config_with_channel`: channel config preserved

### Phase 3 (reconnect)
- `test_strict_resilience_disconnect`: `NetworkResilience::Strict` returns `Disconnected` immediately
- `test_resilient_resilience_continues`: `NetworkResilience::Resilient` continues (mock ggrs event)
- `test_offline_resilience_ignores`: `NetworkResilience::Offline` ignores `NetworkInterrupted`
- `test_resilient_downgrades_after_threshold`: `Resilient` becomes `Strict` after `input_delay * 4` frames

### Phase 5 (matchbox server)
- Manual test: `cargo run --bin matchbox-signaling`, connect 2 engine instances, verify they see each other

### Phase 6 (wasm)
- Manual test: `cargo build --target wasm32-unknown-unknown` succeeds
  (only the rend3 + engine-core crates; not the server or the matchbox
  signaling binary)

## Migration plan

Existing code is **not** changed until each phase is complete. The
`GgrsGameSession` API gains new methods (peer_state, connected_peers,
network_resilience) without removing old ones. The `start_matchbox_session`
function in `main.rs` is refactored in place to call the new
`matchbox_session` helpers.

No database migrations, no configuration file format changes, no
breaking changes to existing public APIs.
