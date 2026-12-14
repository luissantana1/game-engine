# Unified Data Model

Consolidated from specs 001, 002, 003.

## Core Entities

### Entity (ECS)
```
EntityId(u64) ──[has]──► Component (via Archetype)
     │
     ├── MeshRenderer { mesh, material, visible }
     ├── Transform { position, rotation, scale }
     ├── Camera { fov, near, far, clear_color }
     ├── Light { type, color, intensity, range }
     ├── Networked { peer_id, input_prediction, interpolation }
     ├── Player { handle: usize }
     └── Rollback { id: u64, registered_components: Vec<TypeId> }
```

### Input Model (003)
```
FrameInputs {
    frame: u64,
    local: PlayerInput { buttons: u8, analog_x: f32, analog_y: f32 },
    remote: Vec<(PeerId, PlayerInput)>,
}

PlayerInput: u8 bitmask
    INPUT_UP    = 1 << 0
    INPUT_DOWN  = 1 << 1
    INPUT_LEFT  = 1 << 2
    INPUT_RIGHT = 1 << 3
    INPUT_FIRE  = 1 << 4
    // bits 5-7 reserved

LocalInputs<Config> { map: HashMap<PlayerHandle, u8> }
PlayerInputs<Config> { ordered inputs per player per frame }
```

### Rendering Model (001 + 002)
```
Scene {
    renderables: Vec<Renderable>,
    cameras: Vec<CameraHandle>,
    lights: Vec<Light>,
    ambient_light: [f32; 3],
}

Renderable {
    mesh: MeshHandle,
    material: MaterialHandle,
    transform: [[f32; 4]; 4],  // row-major 4x4 matrix
}

Material {
    base_color: [f32; 4],
    metallic: f32,
    roughness: f32,
    emissive: [f32; 3],
    albedo_texture: Option<TextureHandle>,
    normal_texture: Option<TextureHandle>,
    metallic_roughness_texture: Option<TextureHandle>,
}

Light {
    position: [f32; 3],
    color: [f32; 3],
    intensity: f32,
    light_type: LightType,  // Directional | Point | Spot
}

CameraParams {
    position: [f32; 3],
    target: [f32; 3],
    up: [f32; 3],
    fov_y_radians: f32,
    near_plane: f32,
    far_plane: f32,
}
    → view_matrix() -> Matrix4<f32>
    → projection_matrix(aspect: f32) -> Matrix4<f32>
```

### Resource Management (002)
```
ResourceHandle<T> {
    id: String,
    manager: Weak<ResourceManager>,
}

ResourceManager {
    resources: HashMap<TypeId, HashMap<String, Arc<dyn Resource>>>,
    ref_counts: HashMap<(TypeId, String), u32>,
}

Resource trait:
    fn id(&self) -> &str
    fn load(&mut self) -> bool
    fn unload(&mut self)
```

### Rollback Model (003)
```
RollbackSession {
    type: P2P | SyncTest,
    players: Vec<PlayerHandle>,
    input_delay: u32,
    frame: u64,
    state_history: RingBuffer<(u64, WorldSnapshot)>,
}
// 2026-12-13: implemented by GGRS. Snapshots are saved/loaded through
// GGRS `SaveGameState`/`LoadGameState` requests (`ggrs_session.rs`);
// there is no engine-side state ring buffer.

RollbackComponent<T> {
    register: fn(TypeId) -> RollbackFn,
    checksum: Option<fn(&T) -> u64>,
}

RollbackIdProvider {
    next_id: u64,
}

DesyncDetection {
    mode: Off | On { interval: u32 },
}
```

### Network Transport (004)

```
Packet {
    JoinRequest { player_name, version }
    JoinAccept { peer_id, session_id, server_tick_rate }
    InputFrame { frame, local_inputs }
    StateChecksum { frame }
    ChecksumResponse { frame, checksum }
    Ping(u64), Pong(u64), Disconnect, Kick { reason }
}

Transport trait:
    send_to(data, addr) -> Result
    recv_from(buf) -> Result<(usize, SocketAddr)>
    local_addr() -> Result<SocketAddr>

UdpTransport: Transport for std::net::UdpSocket

ClientSession {
    transport: UdpTransport,
    state: Disconnected | Connecting | Connected | InGame,
    peer_id: PeerId,
    server_addr: SocketAddr,
    rtt_ms: f64,
}

GameServer {
    config: ServerConfig,
    transport: UdpTransport,
    sessions: Vec<MatchSession>,
}

MatchSession {
    id: u64,
    peers: Vec<ConnectedPeer>,
    frame: u64,
}

ConnectedPeer {
    peer_id: PeerId,
    addr: SocketAddr,
    player_name: String,
    last_heard: Instant,
    rtt_ms: f64,
}
```

## Relationships

```
Entity ──[has]──► Component ──[stored in]──► Archetype
Scene ──[contains]──► Renderable ──[references]──► MeshHandle
Scene ──[contains]──► Light
CameraParams ──[produces]──► view/projection matrices ──[consumed by]──► Renderer
FrameInputs ──[consumed by]──► RollbackSession ──[produces]──► FrameResult
PlayerInput ──[encoded in]──► u8 bitmask
ResourceHandle ──[resolves to]──► T via ResourceManager
ModPackage ──[overrides]──► Asset ──[loaded by]──► ResourceManager
GameServer ──[has]──► 0..* MatchSession ──[has]──► 0..N ConnectedPeer
ClientSession ──[wraps]──► UdpTransport ──[sends/receives]──► GameServer
Packet ──[serialized via]──► bincode ──[sent over]──► UDP
```

## Validation Rules

- Frame numbers MUST be monotonically increasing in state history
- Input bitmasks MUST use only bits 0-4 (reserved bits 5-7)
- All gameplay components MUST be registered for rollback
- Transforms in rollback schedule MUST be deterministic (no NaN, no -0.0)
- Resource handles MUST be validated before use
- Asset paths MUST NOT contain `..` (directory traversal protection)
- Packet version strings MUST match between client and server
- Frame numbers MUST be monotonically increasing from each client in transport packets
- Peers MUST send at least one packet per disconnect_timeout to avoid timeout
