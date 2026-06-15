# Data Model: Rollback Netcode Engine

## Core Entities

### Entity

The fundamental game object identified by a unique ID. All gameplay objects
are entities with attached components.

| Field | Type | Description |
|-------|------|-------------|
| id | EntityId (u64) | Unique identifier, never reused |
| generation | u32 | Version counter for ID reuse safety |

### Component

Attachable data for entities. Defined as plain Rust structs. The ECS stores
components in contiguous archetype arrays.

Examples of built-in components:
- **Transform**: position, rotation, scale (Vec3 + Quat)
- **MeshRenderer**: mesh handle, material handle, visible flag
- **Camera**: field of view, near/far plane, clear color
- **Light**: type (directional/point/spot), color, intensity, range
- **Networked**: peer ID, input prediction state, interpolation state
- **Health**: current/max HP, invincibility frames
- **RigidBody**: velocity, mass, collision shape reference

### Archetype

A set of component types that entities can belong to. Entities with the same
archetype are stored in contiguous arrays for cache efficiency.

| Field | Type | Description |
|-------|------|-------------|
| id | ArchetypeId (u16) | Archetype identifier |
| component_types | Vec<ComponentTypeId> | Canonical sorted list of component types |
| entity_count | u32 | Current number of entities in this archetype |

### Game State

A complete snapshot of all entity-component data at a given frame. Used by
rollback netcode to save/restore states for correction.

| Field | Type | Description |
|-------|------|-------------|
| frame | u64 | Absolute frame number |
| archetypes | Vec<ArchetypeSnapshot> | Per-archetype component data |
| checksum | u64 | Deterministic hash for desync detection |

### Mod Package

A directory containing assets and configuration that override or extend the
base game.

| Field | Type | Description |
|-------|------|-------------|
| name | String | Unique mod identifier (from manifest) |
| version | String | Semver version string |
| priority | u32 | Load priority (higher = wins conflicts) |
| asset_overrides | Vec<AssetPath> | List of assets this mod replaces |
| config | Map<String, Value> | Mod-specific configuration values |

### Asset

A loaded resource (mesh, texture, material, shader, config) identified by a
virtual path. Assets are referenced by handle for GPU residency tracking.

| Field | Type | Description |
|-------|------|-------------|
| handle | AssetHandle (u64) | Internal asset ID |
| path | String | Virtual path (e.g., `characters/hero.gltf`) |
| source | AssetSource | Base game or specific mod package |
| ref_count | u32 | Number of active references |

### Netcode Session

Represents an active multiplayer session with connected peers.

| Field | Type | Description |
|-------|------|-------------|
| session_id | u64 | Unique session identifier |
| host_peer | PeerId | The designated host peer |
| peers | Vec<Peer> | Connected peers with connection info |
| config | SessionConfig | Latency settings, max peers, etc. |
| rollback_window | u32 | Number of frames to keep in history |

## Relationships

```
Entity --[has]--> Component (via Archetype)
Archetype --[contains]--> Entity[array]
GameState --[snapshots]--> ArchetypeSnapshot[array]
ModPackage --[overrides]--> Asset
Asset --[loaded_from]--> ModPackage (optional)
NetcodeSession --[manages]--> Peer
Peer --[owns]--> Networked (component)
```

## State Transitions

### Entity Lifecycle
```
Created (spawn) → Active → Destroyed (despawn)
                    ↓
              State saved → rollback → state restored
```

### Netcode Session
```
Created → Syncing → InGame → Disconnected
           ↓          ↓
       Timeout    Rollback correction
```

### Mod Loading
```
Discovered → Manifest parsed → Priority sorted → Assets registered
                                                    ↓
                                              Ready (on next scene load)
```

## Validation Rules

- Entity IDs MUST be unique within a session
- Component types per archetype MUST be sorted and deduplicated
- Frame numbers MUST be monotonically increasing in state history
- Rollback window MUST be at least 2 frames (minimum for correction)
- Mod version MUST be a valid semver string
- Asset paths MUST NOT contain `..` (directory traversal protection)
- Peer IDs MUST be unique within a netcode session
