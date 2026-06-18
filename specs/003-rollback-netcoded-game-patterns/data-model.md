# Data Model: Rollback Game Patterns

Extends the [unified data model](../000-master-roadmap/data-model.md) with game-specific types.

## Input Model

```rust
/// Bitmask input encoding (fits in a single u8)
pub const INPUT_UP: u8    = 1 << 0;  // 0x01
pub const INPUT_DOWN: u8  = 1 << 1;  // 0x02
pub const INPUT_LEFT: u8  = 1 << 2;  // 0x04
pub const INPUT_RIGHT: u8 = 1 << 3;  // 0x08
pub const INPUT_FIRE: u8  = 1 << 4;  // 0x10
// bits 5-7 reserved for future use

/// Extract a 2D direction vector from input bits
pub fn direction(input: u8) -> Vec2 {
    let mut d = Vec2::ZERO;
    if input & INPUT_UP != 0    { d.y += 1.0; }
    if input & INPUT_DOWN != 0  { d.y -= 1.0; }
    if input & INPUT_RIGHT != 0 { d.x += 1.0; }
    if input & INPUT_LEFT != 0  { d.x -= 1.0; }
    d.normalize_or_zero()
}

/// Check if the fire button is pressed
pub fn fire(input: u8) -> bool {
    input & INPUT_FIRE != 0
}
```

## Player Model

```rust
/// Marker + data for player entities
#[derive(Component, Clone, Copy)]
pub struct Player {
    pub handle: usize,  // 0 = player 1, 1 = player 2, etc.
}

/// Movement direction (updated every frame by move_players)
#[derive(Component, Clone, Copy)]
pub struct MoveDir(pub Vec2);

/// Cooldown for bullet firing
#[derive(Component, Clone, Copy)]
pub struct BulletReady(pub bool);

/// Marker for bullet entities
#[derive(Component, Clone, Copy)]
pub struct Bullet;
```

## Session Model

```rust
/// Session types
pub enum Session<C: GgrsConfig> {
    P2P(P2PSession<C>),
    SyncTest(SyncTestSession<C>),
}

/// Configuration for a session
pub struct SessionConfig {
    pub max_players: u8,
    pub input_delay: u32,         // frames (2 ≈ 33ms at 60fps)
    pub rollback_window: u32,     // frames of history (default: 64)
    pub desync_detection: DesyncDetection,
}

pub enum DesyncDetection {
    Off,
    On { interval: u32 },  // exchange checksums every N frames
}

/// Player type in a session
pub enum PlayerType {
    Local,
    Remote(PeerId),
}
```

## Rollback Model

```rust
/// Marker component for entities that participate in rollback
#[derive(Component)]
pub struct Rollback {
    pub id: u64,          // unique rollback ID
}

/// Provides unique rollback IDs
pub struct RollbackIdProvider {
    next_id: u64,
}

impl RollbackIdProvider {
    pub fn next_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

/// Registered component types for rollback
pub struct RollbackRegistry {
    /// Clone-based rollback components
    clone_components: HashSet<TypeId>,
    /// Copy-based rollback components  
    copy_components: HashSet<TypeId>,
    /// Checksum functions per component type
    checksums: HashMap<TypeId, fn(&dyn Component) -> u64>,
}
```

## GGRS Event Model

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

## Game State Model

```rust
/// Per-frame resources available in the rollback schedule
pub struct PlayerInputs<C: GgrsConfig>(pub Vec<(C::Input, Option<PeerId>)>);
pub struct LocalInputs<C: GgrsConfig>(pub HashMap<PlayerHandle, C::Input>);
pub struct LocalPlayers(pub Vec<PlayerHandle>);

/// Result from advancing a frame
pub struct FrameResult {
    pub frame: u64,
    pub rollback_count: u32,
    pub desync_detected: bool,
    pub confirmed_frame: u64,
}
```

## Key Relationships

```
Player entity:
    Player { handle } + Transform + MoveDir + BulletReady + Rollback { id }
    
Bullet entity:
    Bullet + Transform + MoveDir + Rollback { id }

Session:
    SessionConfig ──► SessionBuilder ──► Session::P2P | Session::SyncTest
    
Input flow:
    Keyboard → read_local_inputs() → LocalInputs<Config> → Session.advance_frame()
    Session → PlayerInputs<Config> → gameplay systems
    
Rollback flow:
    advance_frame() {
        save_state() → WorldSnapshot
        apply_inputs(remote)
        run_simulation(GgrsSchedule)
        compare_checksums()
        if mismatch: restore_snapshot() → log desync
    }
```
