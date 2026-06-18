# Engine Core API (engine-core crate) — Final Target

## Public API Surface

```rust
/// Top-level engine configuration.
pub struct EngineConfig {
    pub window_size: (u32, u32),
    pub vsync: bool,
    pub mod_dirs: Vec<PathBuf>,
    pub session: Option<SessionConfig>,
}

/// The main engine orchestrator.
pub struct Engine {
    renderer: Renderer,
    session: Option<Session<Config>>,
    world: World,
    asset_server: AssetServer,
    // ...
}

impl Engine {
    pub fn new(config: EngineConfig) -> Result<Self, EngineError>;
    pub fn run(self) -> Result<(), EngineError>;  // main loop (input → rollback → render)
}
```

## CLI Arguments (via clap)

```rust
use clap::Parser;

#[derive(Parser, Resource, Debug, Clone)]
pub struct Args {
    /// Run in synctest mode (local players, simulated rollback)
    #[clap(long)]
    pub synctest: bool,

    /// Input delay in frames (default: 2)
    #[clap(long, default_value = "2")]
    pub input_delay: usize,

    /// Host port for p2p session
    #[clap(long)]
    pub port: Option<u16>,

    /// Remote address to connect to (e.g., "127.0.0.1:9000")
    #[clap(long)]
    pub connect: Option<String>,

    /// Directory for mod assets
    #[clap(long)]
    pub mod_dir: Option<PathBuf>,
}
```

## Main Loop Structure

```rust
fn run(self) {
    loop {
        // 1. Process window events (input, resize, close)
        event_loop.poll_events();

        // 2. Read local inputs → LocalInputs<Config>
        system_read_local_inputs();

        // 3. If p2p/synctest session active:
        //    - Push local inputs to session
        //    - Receive remote inputs
        //    - Run GgrsSchedule (rollback loop):
        //        loop {
        //            restore snapshot → apply inputs → advance simulation
        //        }
        //
        //    - Get confirmed game state
        if let Some(session) = &mut self.session {
            session.advance_frame(inputs);
        }

        // 4. Render confirmed state
        self.renderer.render_frame(&scene, &camera);
    }
}
```

## Systems (non-rollback)

```rust
/// Camera follows local player (render-only, not in rollback schedule).
fn camera_follow_system(
    local_players: Res<LocalPlayers>,
    players: Query<(&Player, &Transform)>,
    mut cameras: Query<&mut Transform, (With<Camera>, Without<Player>)>,
);

/// Handle GGRS events (desync warnings, disconnections).
fn handle_ggrs_events(mut session: ResMut<Session<Config>>);
```

## Systems (rollback schedule)

```rust
/// Move players based on input direction.
fn move_players(
    inputs: Res<PlayerInputs<Config>>,
    mut players: Query<(&mut Transform, &Player)>,
);

/// Fire bullets on input press.
fn fire_bullets(
    mut commands: Commands,
    inputs: Res<PlayerInputs<Config>>,
    mut players: Query<(&Transform, &Player, &mut BulletReady, &MoveDir)>,
);

/// Move bullets along their direction.
fn move_bullets(
    mut bullets: Query<(&mut Transform, &MoveDir), With<Bullet>>,
);

/// Detect bullet-player collisions and despawn players.
fn kill_players(
    mut commands: Commands,
    players: Query<(Entity, &Transform), (With<Player>, Without<Bullet>)>,
    bullets: Query<&Transform, With<Bullet>>,
);
```

## System Ordering (critically important for determinism)

```rust
// In GgrsSchedule:
// 1. move_players
// 2. reload_bullet
// 3. fire_bullets (after move_players, after reload_bullet)
// 4. move_bullets (after fire_bullets)
// 5. kill_players (after move_bullets, after move_players)

.add_systems(
    GgrsSchedule,
    (
        move_players,
        reload_bullet,
        fire_bullets.after(move_players).after(reload_bullet),
        move_bullets.after(fire_bullets),
        kill_players.after(move_bullets).after(move_players),
    ),
);
```

## Error Handling

```rust
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("Renderer error: {0}")]
    Renderer(#[from] RenderError),
    #[error("Netcode error: {0}")]
    Netcode(#[from] NetError),
    #[error("Asset error: {0}")]
    Asset(#[from] AssetError),
    #[error("Configuration error: {0}")]
    Config(String),
}
```
