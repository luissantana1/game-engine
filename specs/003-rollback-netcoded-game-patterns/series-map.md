# Series Map: Extreme Bevy → Our Codebase

Part-by-part mapping of the [Extreme Bevy](https://johanhelsing.studio/posts/extreme-bevy) series.

---

## Part 1: Box Moving Game

**URL**: https://johanhelsing.studio/posts/extreme-bevy
**Our phase**: Phase 2 (Rollback Core)

| Concept | Bevy (tutorial) | Our Rust |
|---------|----------------|----------|
| Engine setup | `App::new().add_plugins(DefaultPlugins)` | `Engine::new(config)` |
| Web build | `wasm32-unknown-unknown` + `wasm-server-runner` | Same target, same tooling |
| Camera | `Camera2d` + `OrthographicProjection` | `CameraParams` (3D perspective, 2D deferred) |
| Player sprite | `Sprite { color, custom_size }` | `Renderable { mesh, material, transform }` |
| Movement | `Query<&mut Transform, With<Player>>` + `ButtonInput<KeyCode>` | `read_local_inputs()` → `PlayerInputs<Config>` → simulation |
| Bitmask input | `INPUT_UP/DOWN/LEFT/RIGHT/FIRE` as `u8` | Same constants in `rollback-net/src/input.rs` |
| Matchbox socket | `MatchboxSocket::new_unreliable(room_url)` | `Transport` trait in `rollback-net/src/transport.rs` |
| GGRS session | `SessionBuilder::<Config>::new().with_num_players().with_input_delay().add_player().start_p2p_session()` | `SessionBuilder` in `rollback-net/src/session.rs` |
| Config type | `type Config = bevy_ggrs::GgrsConfig<u8, PeerId>` | `type Config = GgrsConfig<u8, PeerId>` |
| ReadInputs schedule | `.add_systems(ReadInputs, read_local_inputs)` | Dedicated schedule in engine-core main loop |
| GgrsSchedule | `.add_systems(GgrsSchedule, move_player)` | Rollback-aware system execution |

**Implementation notes**:
- Bevy's `Res<PlayerInputs<Config>>` becomes a custom resource passed to systems
- `time.delta_secs()` is replaced with fixed timestep (1/60) in rollback schedule
- Bevy's `Commands` entity spawning becomes `World::spawn()`

---

## Part 2: Camera and Background

**URL**: https://johanhelsing.studio/posts/extreme-bevy-2
**Our phase**: Phase 4 (Networking & State)

| Concept | Bevy (tutorial) | Our Rust |
|---------|----------------|----------|
| Module organization | `input.rs`, `components.rs` | Same pattern in `engine-core/src/` |
| Camera follow | `Query<&mut Transform, (With<Camera>, Without<Player>)>` | `camera_follow_system()` in non-rollback schedule |
| Grid background | Sprites as lines in `setup` | Rendered as static geometry in Scene |
| Map boundaries | `clamp()` in move system | Same — clamp in move_players |
| Non-rollback systems | `.add_systems(Update, camera_follow)` | Engine-core main loop (outside rollback schedule) |

**Implementation notes**:
- Camera follow runs in `Update` (not `GgrsSchedule`) — it's client-only, doesn't affect shared state
- Map boundaries should use deterministic clamping that works identically on all peers

---

## Part 3: Adding Violence

**URL**: https://johanhelsing.studio/posts/extreme-bevy-3
**Our phase**: Phase 4 (Networking & State)

| Concept | Bevy (tutorial) | Our Rust |
|---------|----------------|----------|
| Asset loading | `bevy_asset_loader`, `AssetCollection`, loading states | `ResourceManager::load::<Texture>()` |
| State machine | `GameState::AssetLoading → Matchmaking → InGame` | `Engine` internal state machine |
| Fire input | `fire(input)` helper + `BulletReady` cooldown | Same in `input.rs` |
| System ordering | `.after(move_players).after(reload_bullet)` | Explicit `.after()`/`.before()` in schedule |
| System chains | `.chain()` vs `.after()` | Prefer `.after()` for explicitness |
| Bullet spawning | `commands.spawn((…)).add_rollback()` | `World::spawn()` + add rollback marker |
| Collision | Circle distance: `distance < PLAYER_RADIUS + BULLET_RADIUS` | Same math, deterministic |
| Despawning | `commands.entity(player).despawn()` | `World::despawn()` — must restore on rollback |
| MoveDir component | Track facing direction for bullet spawn direction | Same in `components.rs` |

**Key lesson**: ALL components on a despawnable entity MUST be registered for rollback (including `Sprite`, `Player` marker, etc.) — otherwise rollback restore produces incomplete entities.

---

## Part 3.5: Detecting Desyncs

**URL**: https://johanhelsing.studio/posts/extreme-bevy-desync-detection
**Our phase**: Phase 2 (Rollback Core)

| Concept | Bevy (tutorial) | Our Rust |
|---------|----------------|----------|
| Synctest session | `session_builder.start_synctest_session()` | Same in `rollback-net/src/simulation.rs` |
| CLI args | `clap::Parser` with `--synctest`, `--input-delay` | Same in `engine-core/src/args.rs` |
| Run conditions | `.run_if(synctest_mode)` | Different schedule configuration |
| Checksum hasher | `bevy_ggrs::checksum_hasher()` | Custom deterministic hasher in `rollback-net/src/checksum.rs` |
| checksum_component | `.checksum_component::<Transform>(checksum_transform)` | Same pattern |
| Transform checksum | `to_bits().hash(&mut hasher)` for each f32 | Same — must avoid NaN/-0.0 |
| Component registration bug | `rollback_component_with_copy::<Player>()` and `::<Sprite>()` | Register ALL entity components |
| DesyncDetection | `.with_desync_detection_mode(DesyncDetection::On { interval: 1 })` | Same in SessionConfig |
| GGRS events | `GgrsEvent::DesyncDetected { local_checksum, remote_checksum, frame }` | Same event type |

**Key lesson**: The "invisible player after rollback" bug from the tutorial is the canonical example of why component registration completeness matters.

---

## Part 4: Keeping Score

**URL**: https://johanhelsing.studio/posts/extreme-bevy-4
**Our phase**: Phase 4 (Networking & State)

| Concept | Bevy (tutorial) | Our Rust |
|---------|----------------|----------|
| Score resource | `ResMut<Score>` | `World` component or dedicated resource |
| Respawn | Timer-based respawn after death | Same — deterministic timer in rollback schedule |
| UI | Text sprites | ImGui (Phase 5 of 002) or Sprite-based text |

---

## Part 5: Procedural Generation

**URL**: https://johanhelsing.studio/posts/extreme-bevy-5
**Our phase**: Phase 4 (Networking & State)

| Concept | Bevy (tutorial) | Our Rust |
|---------|----------------|----------|
| Deterministic RNG | Seeded PRNG (not `rand::thread_rng()`) | Same in `rollback-net/src/rng.rs` |
| Map generation | Tile placement from RNG | Same — must be identical across peers |
| RNG in rollback | RNG state is part of game state | Include RNG seed in WorldSnapshot |

---

## Part 6: Sprite Animations

**URL**: https://johanhelsing.studio/posts/extreme-bevy-6
**Our phase**: Phase 4 (Networking & State)

| Concept | Bevy (tutorial) | Our Rust |
|---------|----------------|----------|
| Animation state | `AnimationIndices`, `AnimationTimer` components | Same component pattern |
| Frame cycling | Timer-based frame advance | Deterministic frame-based (not wall-clock) |
| Animation in rollback | Animated sprites desync if animation state not registered | Register animation components for rollback |
