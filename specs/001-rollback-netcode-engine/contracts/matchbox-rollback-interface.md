# API Contract: Matchbox/GGRS Rollback Subsystem

**Date**: 2026-06-24
**Spec**: [../spec-matchbox-rollback.md](../spec-matchbox-rollback.md)
**Plan**: [../plan-matchbox-rollback.md](../plan-matchbox-rollback.md)

This contract documents the public API surface of the rollback netcode
subsystem after the matchbox-0.14 / ggrs-0.11 refactor. Changes from
the current implementation are marked **[NEW]**.

## 1. `rollback-net::ggrs_session` (modified)

### 1.1 `NetworkResilience` enum **[NEW]**

```rust
/// Policy for handling network interruptions in a ggrs P2P session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NetworkResilience {
    /// Immediately end the session on any interruption (strict, current default).
    Strict,
    /// Continue advancing the session during interruptions; downgrade
    /// to `Strict` after `input_delay * 4` consecutive interrupted frames.
    #[default]
    Resilient,
    /// Ignore `NetworkInterrupted` events; advance the session locally.
    Offline,
}
```

### 1.2 `GgrsConfig`

```rust
/// ggrs configuration for the engine: packed inputs, `WorldSnapshot` state,
/// matchbox `PeerId` addresses.
pub struct GgrsConfig;

impl Config for GgrsConfig {
    type Input = GgrsInput;
    type State = WorldSnapshot;
    type Address = PeerId;
}
```

**Unchanged from current implementation.**

### 1.3 `GgrsInput`

```rust
/// Packed input representation sent over the network by ggrs.
#[derive(Copy, Clone, PartialEq, Default, Serialize, Deserialize)]
#[repr(C)]
pub struct GgrsInput {
    pub buttons: u32,
    pub analog_x: i16,    // quantized, scaled by 1000
    pub analog_y: i16,    // quantized, scaled by 1000
    pub _pad: u16,
}

impl From<PlayerInput> for GgrsInput { /* ... */ }
impl From<GgrsInput> for PlayerInput { /* ... */ }
```

**Unchanged from current implementation.**

### 1.4 `GgrsSessionVariant`

```rust
pub enum GgrsSessionVariant {
    SyncTest(Box<ggrs::SyncTestSession<GgrsConfig>>),
    P2P(Box<ggrs::P2PSession<GgrsConfig>>),
}
```

**Unchanged.**

### 1.5 `GgrsGameSession` (extended)

```rust
pub struct GgrsGameSession {
    // Existing fields:
    session: GgrsSessionVariant,
    world: World,
    schedule: RollbackSchedule,
    registry: RollbackRegistry,
    rollback_count: u32,

    // [NEW] Phase 1 — peer observation
    // ...

    // [NEW] Phase 3 — resilience
    resilience: NetworkResilience,
    interrupted_frames: u32,
}

impl GgrsGameSession {
    // === Construction ===

    pub fn new_synctest(
        num_players: usize,
        input_delay: usize,
        check_distance: usize,
        schedule: RollbackSchedule,
        registry: RollbackRegistry,
    ) -> Result<Self, NetError>;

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

    // === Observation [NEW] ===

    /// Get the ggrs `PeerState` for a given peer. Returns `None` if the
    /// peer is not in this session (e.g. local player in synctest mode).
    pub fn peer_state(&self, peer: PeerId) -> Option<ggrs::PeerState>;

    /// Return the list of currently connected peer IDs (P2P mode only).
    /// In synctest mode, returns the local player handles.
    pub fn connected_peers(&self) -> Vec<PeerId>;

    /// Get the current network resilience policy.
    pub fn network_resilience(&self) -> NetworkResilience;

    /// Set the network resilience policy. Takes effect on the next
    /// `advance_frame` call.
    pub fn set_network_resilience(&mut self, r: NetworkResilience);

    // === State accessors (unchanged) ===

    pub fn world(&self) -> &World;
    pub fn world_mut(&mut self) -> &mut World;
    pub fn registry(&self) -> &RollbackRegistry;
    pub fn registry_mut(&mut self) -> &mut RollbackRegistry;
    pub fn current_frame(&self) -> u64;
    pub fn player_count(&self) -> usize;
    pub fn state(&self) -> Option<SessionState>;

    // === Input / frame driving (unchanged signatures) ===

    pub fn add_local_input(&mut self, player_handle: PlayerHandle, input: PlayerInput);
    pub fn poll_remote_clients(&mut self);
    pub fn advance_frame(&mut self) -> FrameResult;
}
```

**Behavior change in `advance_frame`** **[NEW]**:

When `NetworkInterrupted` is reported by ggrs, the new behavior depends
on `network_resilience()`:
- `Strict`: emit `Disconnected` event immediately (current behavior)
- `Resilient`: increment `interrupted_frames`; emit `NetworkInterrupted`
  if `interrupted_frames <= input_delay * 4`, otherwise downgrade to
  `Strict` and emit `Disconnected`
- `Offline`: ignore the event, do not increment

When `NetworkResumed` is reported, reset `interrupted_frames` to 0.

**Behavior change in `map_ggrs_event`** **[NEW bug fix]**:

The `player: u8` field in the ggrs event payload is now propagated
through to the `GgrsEvent` enum. Previously, all events hardcoded
`player: 0`.

### 1.6 `GgrsEvent` (unchanged signature, fixed `player` propagation)

```rust
pub enum GgrsEvent {
    Connected { player: u8 },
    Disconnected { player: u8 },
    NetworkInterrupted { player: u8 },
    NetworkResumed { player: u8 },
    DesyncDetected { frame: u64, local_checksum: u64, remote_checksum: u64 },
}
```

## 2. `engine-core::matchbox_session` **[NEW module]**

### 2.1 `MatchboxSessionConfig`

```rust
#[derive(Debug, Clone)]
pub struct MatchboxSessionConfig {
    /// Full WebRTC signaling URL, e.g. `ws://127.0.0.1:3536/room?next=2`.
    pub room_url: String,

    /// Input delay in frames (forwarded to ggrs SessionBuilder).
    pub input_delay: usize,

    /// Channel configuration. Default: `ChannelConfig::reliable()` with
    /// reasonable defaults (retransmits = 0 for low-latency, ordered = true).
    pub channel: ChannelConfig,

    /// Optional ICE servers (STUN/TURN). If empty, only public IP is used.
    pub ice_servers: Vec<RtcIceServerConfig>,
}

impl Default for MatchboxSessionConfig {
    fn default() -> Self {
        Self {
            room_url: String::new(),
            input_delay: 2,
            channel: ChannelConfig::reliable(),
            ice_servers: Vec::new(),
        }
    }
}
```

### 2.2 `connect_matchbox`

```rust
/// Connect to the signaling server and build a `WebRtcSocket` with the
/// configured channel options.
///
/// Returns:
/// - `WebRtcSocket`: the socket for sending/receiving peer messages
/// - `MessageLoopFuture`: future that must be awaited (or polled) for
///   the socket to process new connections
/// - `WebRtcChannel`: the first channel, ready to be handed to ggrs
///
/// Does NOT start the ggrs session. The caller is responsible for
/// passing the channel to `GgrsGameSession::new_p2p` and spawning the
/// message loop on a runtime.
pub fn connect_matchbox(
    config: &MatchboxSessionConfig,
) -> Result<(WebRtcSocket, MessageLoopFuture, WebRtcChannel), MatchboxError>;
```

### 2.3 `spawn_message_loop`

```rust
/// Spawn the matchbox message loop on the given thread pool. The
/// future must be awaited for the socket to process new connections.
///
/// Returns `Ok(())` on success. The pool retains the task; the caller
/// can drop the thread pool to detach the task.
pub fn spawn_message_loop(
    pool: &mut futures::executor::ThreadPool,
    future: MessageLoopFuture,
) -> Result<(), MatchboxError>;
```

### 2.4 `MatchboxError`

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

## 3. `engine-core::main` (refactored)

### 3.1 `App::start_matchbox_session` (refactored)

**Current signature** (lines 139-164):
```rust
fn start_matchbox_session(
    room_url: &str,
    input_delay: usize,
) -> Result<(GgrsGameSession, ThreadPool), String>;
```

**New signature** (refactored to use `matchbox_session`):
```rust
fn start_matchbox_session(
    config: &MatchboxSessionConfig,
) -> Result<(GgrsGameSession, ThreadPool), String>;
```

The implementation now delegates to `matchbox_session::connect_matchbox`
and `matchbox_session::spawn_message_loop`.

## 4. `crates/matchbox-signaling` **[NEW crate]**

A new binary crate that runs the matchbox signaling server.

### 4.1 Cargo.toml

```toml
[package]
name = "matchbox-signaling"
version.workspace = true
edition.workspace = true

[[bin]]
name = "matchbox-signaling-server"
path = "src/main.rs"

[dependencies]
matchbox_server = "0.5"
tokio = { version = "1", features = ["full"] }
tracing.workspace = true
tracing-subscriber.workspace = true
anyhow.workspace = true
```

### 4.2 `src/main.rs`

```rust
fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    let port: u16 = std::env::var("MATCHBOX_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3536);
    tracing::info!("starting matchbox signaling server on port {port}");
    matchbox_server::start(port)?;
    Ok(())
}
```

### 4.3 Usage

```bash
cargo run --bin matchbox-signaling-server
# or with a custom port
MATCHBOX_PORT=4000 cargo run --bin matchbox-signaling-server
```

## 5. Migration compatibility

| Old API | New API | Status |
|---------|---------|--------|
| `App::start_matchbox_session(room_url, input_delay)` | `App::start_matchbox_session(config)` | **Breaking** signature change. Updated in same phase. |
| `Args { matchbox: Option<String> }` | `Args { matchbox: Option<String> }` (unchanged; `?next=N` is parsed from the URL via `MatchboxSessionConfig::room_url`) | The new config struct is built from `args.matchbox` + `args.input_delay` in `App::resumed`. `?next=N` query string is parsed and forwarded to matchbox. |
| `WebRtcSocketBuilder::new(url).add_unreliable_channel().build()` (in `main.rs`) | `matchbox_session::connect_matchbox(config)` (in new module) | Internal refactor; same effect (defaults to `unreliable()` channel). |

## 6. Wire format (no changes)

`GgrsInput` wire format is unchanged:
- `buttons: u32` (5 bitmask buttons + 27 reserved)
- `analog_x: i16` (quantized to 0.001)
- `analog_y: i16` (quantized to 0.001)
- `_pad: u16` (alignment)

Snapshot wire format is `WorldSnapshot` from `ecs-core::snapshot` (unchanged).

## 7. Configuration file format (no changes)

There is no project-level configuration file. The only configuration
is via command-line args (`--matchbox`, `--input-delay`, `--mod-dir`).
The `MatchboxSessionConfig` is built from these args in `App::resumed`.

## 8. Error reporting

All new errors are reported via:
- `tracing` macros (`tracing::error!`, `tracing::warn!`, etc.)
- The GUI status display in `engine-core::main::last_event`
- The `WARN:` prefix on Vulkan/Render errors (existing pattern)
- `Result<_, MatchboxError>` returns for programmatic access
