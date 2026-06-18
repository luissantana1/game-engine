# Rollback API (rollback-net crate) — Final Target

## Public API Surface

```rust
/// Configuration for a netcode session.
pub struct SessionConfig {
    pub max_players: u8,
    pub input_delay: u32,         // frames of delay before local input takes effect
    pub rollback_window: u32,     // frames of history kept for rollback
    pub desync_detection: DesyncDetection,
}

pub enum DesyncDetection {
    Off,
    On { interval: u32 },  // exchange checksums every N frames
}

/// Session type: peer-to-peer or local synctest.
pub enum Session<C: GgrsConfig> {
    P2P(P2PSession<C>),
    SyncTest(SyncTestSession<C>),
}

/// Builder pattern for creating sessions.
pub struct SessionBuilder<C: GgrsConfig> { /* private */ }

impl<C: GgrsConfig> SessionBuilder<C> {
    pub fn new() -> Self;
    pub fn with_num_players(self, n: u32) -> Self;
    pub fn with_input_delay(self, frames: u32) -> Self;
    pub fn with_desync_detection_mode(self, mode: DesyncDetection) -> Self;
    pub fn add_player(self, player: PlayerType, handle: PlayerHandle) -> Result<Self, NetError>;
    pub fn start_p2p_session(self, channel: Box<dyn Transport>) -> Result<Session<C>, NetError>;
    pub fn start_synctest_session(self) -> Result<Session<C>, NetError>;
}

pub enum PlayerType {
    Local,
    Remote(PeerId),
}

/// Per-frame input resource (available in GgrsSchedule)
pub struct PlayerInputs<C: GgrsConfig> {
    // ordered by player handle
    pub fn get(&self, handle: PlayerHandle) -> (C::Input, Option<PeerId>);
}

impl<C: GgrsConfig> std::ops::Index<PlayerHandle> for PlayerInputs<C> {
    type Output = (C::Input, Option<PeerId>);
}
```

## Input Handling

```rust
/// Trait for defining the input type and its encoding.
pub trait GgrsConfig {
    type Input: Copy + Debug + PartialEq + Serialize + Deserialize + Default;
    type Address: Debug + PartialEq + Eq + Hash + Clone + Serialize + Deserialize;
}

/// Example for a 2D fighting game with bitmask input:
pub type Config = GgrsConfig<u8, PeerId>;

// Bitmask constants:
pub const INPUT_UP: u8    = 1 << 0;
pub const INPUT_DOWN: u8  = 1 << 1;
pub const INPUT_LEFT: u8  = 1 << 2;
pub const INPUT_RIGHT: u8 = 1 << 3;
pub const INPUT_FIRE: u8  = 1 << 4;

pub fn direction(input: u8) -> Vec2;
pub fn fire(input: u8) -> bool;

/// Resource for reading local player inputs.
pub struct LocalInputs<C: GgrsConfig>(pub HashMap<PlayerHandle, C::Input>);

/// Resource identifying which players are local.
pub struct LocalPlayers(pub Vec<PlayerHandle>);
```

## Rollback Component Registration

```rust
/// Register a component that can be rolled back via Clone.
pub fn rollback_component_with_clone<T: Component + Clone>(app: &mut App);

/// Register a component that can be rolled back via Copy.
pub fn rollback_component_with_copy<T: Component + Copy>(app: &mut App);

/// Register a component for checksum-based desync detection.
pub fn checksum_component<T: Component>(app: &mut App, checksum_fn: fn(&T) -> u64);

/// Register an entity for rollback (adds rollback ID + tracking).
pub fn add_rollback(commands: &mut Commands, entity: EntityBuilder);

/// Provides unique rollback IDs for entities.
pub struct RollbackIdProvider { /* private */ }
impl RollbackIdProvider {
    pub fn next_id(&mut self) -> u64;
}
```

## Deterministic Checksum

```rust
/// Returns a deterministic hasher (stable across Rust versions).
pub fn checksum_hasher() -> impl Hasher;

/// Checksum a Transform component (example implementation).
pub fn checksum_transform(transform: &Transform) -> u64 {
    let mut hasher = checksum_hasher();
    assert!(transform.is_finite());
    transform.translation.x.to_bits().hash(&mut hasher);
    transform.translation.y.to_bits().hash(&mut hasher);
    transform.translation.z.to_bits().hash(&mut hasher);
    transform.rotation.x.to_bits().hash(&mut hasher);
    transform.rotation.y.to_bits().hash(&mut hasher);
    transform.rotation.z.to_bits().hash(&mut hasher);
    transform.rotation.w.to_bits().hash(&mut hasher);
    hasher.finish()
}
```

## Events

```rust
pub enum GgrsEvent<C: GgrsConfig> {
    Disconnected { player: PlayerHandle },
    NetworkInterrupted { player: PlayerHandle, disruption: Duration },
    NetworkResumed { player: PlayerHandle },
    DesyncDetected {
        frame: u64,
        local_checksum: u64,
        remote_checksum: u64,
    },
    WaitRecommendation { wait_ms: u64 },
}
```

## Scheduling

```rust
// ReadInputs schedule — runs once per frame to collect local input
pub struct ReadInputs;

// GgrsSchedule — runs 0 or more times per frame for rollback simulation
pub struct GgrsSchedule;
```

## Determinism Guarantee

- `advance_frame` MUST produce identical output given identical ordered inputs on all peers
- All gameplay-modifying components MUST be registered for rollback
- Floating-point operations MUST avoid NaN and -0.0
- Hash iteration order MUST NOT affect simulation output
- System time and random entropy MUST NOT be used in rollback schedule
