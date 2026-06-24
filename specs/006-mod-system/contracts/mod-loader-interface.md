# API Contract: Mod System Overhaul

**Date**: 2026-06-24
**Spec**: [../spec-mod-system.md](../spec-mod-system.md)
**Plan**: [../plan-mod-system.md](../plan-mod-system.md)

This contract documents the public API surface of the new mod system.
**Existing** types/methods are marked `[existing]`. **Modified**
types/methods are marked `[modified]`. **New** types/methods are
marked `[NEW]`. All changes are backward-compatible except where
noted (the `resolve_asset` and `AssetServer::resolve_path`
signatures change to return `Result`).

## 1. `crates/mod-loader/Cargo.toml` (modified)

```toml
[package]
name = "mod-loader"
version.workspace = true
edition.workspace = true
publish = false                            # [NEW]

[dependencies]
thiserror.workspace = true
tracing.workspace = true
serde.workspace = true
serde_json.workspace = true
semver = { version = "1", features = ["serde"] }   # [NEW]
uuid = { version = "1", features = ["v4", "serde"] } # [NEW]
tempfile = "3"                              # [NEW, for atomic UUID writeback]
```

## 2. `crates/mod-loader/src/lib.rs` (modified)

```rust
pub mod config;       // [NEW] Phase C.4
pub mod deps;         // [NEW] Phase A.3
pub mod error;        // [modified] new variants
pub mod filter;       // [NEW] Phase A.2
pub mod manifest;     // [modified] new fields, semver Version
pub mod overlay;      // [modified] sort + log overrides
pub mod resolver;     // [modified] return Result

pub use config::ModConfig;                        // [NEW]
pub use deps::{resolve_dependencies, ModDependencyError, ModSet}; // [NEW]
pub use error::ModError;                          // [modified]
pub use filter::ModFilter;                        // [NEW]
pub use manifest::ModManifest;                    // [modified]
pub use overlay::{AssetOverlay, OverlayEntry, OverlaySource}; // [existing]
pub use resolver::resolve_asset;                  // [modified] returns Result
```

## 3. `crates/mod-loader/src/manifest.rs` (modified)

### 3.1 `ModManifest` `[modified]`

```rust
use semver::Version;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ModManifest {
    pub name: String,
    pub version: Version,                  // [modified] was String
    pub id: Uuid,                          // [NEW]
    pub author: Option<String>,
    pub description: Option<String>,
    pub priority: u32,
    pub enabled: bool,                     // [NEW]
    pub min_engine_version: Option<Version>, // [NEW]
    pub assets: Vec<String>,
    pub entities: Vec<ModEntitySpec>,      // [NEW] Phase B.2
    pub dependencies: Vec<String>,
    pub conflicts: Vec<String>,            // [NEW] Phase B.5
    pub config: HashMap<String, serde_json::Value>,
}
```

### 3.2 `ModEntitySpec` `[NEW]`

```rust
#[derive(Debug, Clone, serde::Deserialize)]
pub struct ModEntitySpec {
    pub asset: String,
    pub position: [f32; 3],
    pub rotation: [f32; 4],   // quaternion [x,y,z,w]
    pub scale: [f32; 3],
    pub base_color: [f32; 4],
}
```

### 3.3 `from_file` `[modified]`

```rust
impl ModManifest {
    /// Parse a manifest from a JSON file. If `id` field is missing,
    /// generates a Uuid v4 and writes back to the file (atomic
    /// via tempfile + rename). Returns error on parse failure or
    /// if the writeback fails (in which case the in-memory UUID
    /// is still used for this session).
    pub fn from_file(path: &Path) -> Result<Self, ModError>;
}
```

### 3.4 `discover_mods` `[NEW]`

```rust
/// Discover mods across one or more root directories. Each root is
/// a priority group; earlier roots win on asset conflicts.
/// Returns the union of all manifests, sorted by
/// (root_index, priority DESC, name ASC).
pub fn discover_mods(roots: &[PathBuf]) -> Result<Vec<ModManifest>, ModError>;
```

## 4. `crates/mod-loader/src/filter.rs` (NEW) — Phase A.2

```rust
use std::collections::HashSet;

#[derive(Debug, Clone, Default)]
pub struct ModFilter {
    disabled: HashSet<String>,
}

impl ModFilter {
    pub fn new() -> Self;
    pub fn enable(&mut self, name: &str);
    pub fn disable(&mut self, name: &str);
    pub fn is_enabled(&self, name: &str) -> bool;
    pub fn apply(&self, manifests: Vec<ModManifest>) -> Vec<ModManifest>;
}
```

## 5. `crates/mod-loader/src/deps.rs` (NEW) — Phase A.3

```rust
use crate::manifest::ModManifest;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ModDependencyError {
    #[error("missing dependencies: {0:?}")]
    Missing(Vec<String>),
    #[error("dependency cycle: {0:?}")]
    Cycle(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct ModSet {
    pub manifests: Vec<ModManifest>,
}

/// Topologically sort the manifests so that each mod's dependencies
/// appear before it in the result. Returns error on missing deps
/// or cycles.
pub fn resolve_dependencies(
    manifests: Vec<ModManifest>,
) -> Result<ModSet, ModDependencyError>;

/// Detect conflict pairs (mods that declare each other in `conflicts`).
pub fn resolve_conflicts(manifests: &[ModManifest]) -> Vec<ConflictPair>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictPair {
    pub a: String,
    pub b: String,
}
```

## 6. `crates/mod-loader/src/config.rs` (NEW) — Phase C.4

```rust
use crate::error::ModError;
use crate::manifest::ModManifest;
use serde::de::DeserializeOwned;

pub struct ModConfig;

impl ModConfig {
    /// Get a typed config value from a manifest's `config` map.
    /// Returns `ConfigKeyMissing` if the key is not present, or
    /// `ConfigParse` if the value cannot be deserialized to `T`.
    pub fn get<T: DeserializeOwned>(
        manifest: &ModManifest,
        key: &str,
    ) -> Result<T, ModError>;
}
```

## 7. `crates/mod-loader/src/overlay.rs` (modified) — Phase A.1, A.5

### 7.1 Sort + log overrides `[modified]`

```rust
impl AssetOverlay {
    /// Build a priority-sorted asset overlay from manifests.
    /// - Sorts entries by `(priority DESC, name ASC)` for determinism.
    /// - Dedups by asset_path; logs `tracing::info!` for each override.
    /// - Filters out mods whose name is in the `disabled` set
    ///   (if `filter` is Some).
    pub fn build(
        manifests: &[ModManifest],
        base_dir: &Path,
        filter: Option<&ModFilter>,
    ) -> Self;
}
```

## 8. `crates/mod-loader/src/resolver.rs` (modified) — Phase C.1

### 8.1 `resolve_asset` `[modified — BREAKING]`

```rust
/// Resolve an asset path through the overlay.
/// Returns `Err(AssetNotFound)` if no mod provides the asset
/// AND the base path doesn't exist either.
pub fn resolve_asset(
    overlay: &AssetOverlay,
    path: &str,
    base_path: &Path,
) -> Result<PathBuf, ModError>;
```

**Breaking change**: previously returned `PathBuf` (which could be
non-existent). Callers must update to handle `Result`.

## 9. `crates/mod-loader/src/error.rs` (modified)

```rust
#[derive(Error, Debug)]
pub enum ModError {
    // ... existing variants ...
    #[error("failed to parse mod manifest: {0}")]
    ManifestParse(String),
    #[error("mod not found: {0}")]
    ModNotFound(String),
    #[error("asset path traversal detected: {0}")]
    PathTraversal(String),

    // [NEW] Phase A.3
    #[error("missing dependencies: {0:?}")]
    MissingDeps(Vec<String>),
    #[error("dependency cycle: {0:?}")]
    DependencyCycle(Vec<String>),

    // [NEW] Phase B.6
    #[error("UUID writeback failed for {path}: {source}")]
    UuidWriteback {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    // [NEW] Phase C.1
    #[error("asset not found: {0}")]
    AssetNotFound(String),

    // [NEW] Phase C.2
    #[error("name mismatch (warn mode): dir='{dir_name}', manifest='{manifest_name}'")]
    NameMismatchWarn {
        dir_name: String,
        manifest_name: String,
    },

    // [NEW] Phase C.4
    #[error("config key not found: {0}")]
    ConfigKeyMissing(String),
    #[error("config key '{0}' parse error: {1}")]
    ConfigParse(String, String),
}
```

## 10. `crates/engine-core/src/mod_loading.rs` (modified)

### 10.1 `NameMismatchMode` `[NEW]`

```rust
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NameMismatchMode {
    #[default]
    Error,
    Warn,
}
```

### 10.2 `scan_mod_dir` `[modified — new param]`

```rust
/// Scan a mod directory for mod manifests.
/// `mismatch_mode` controls behavior when directory name doesn't
/// match manifest name (default: Error).
pub fn scan_mod_dir(mod_root: &Path) -> Result<LoadedMods, ModLoadError> {
    scan_mod_dir_with_mode(mod_root, NameMismatchMode::Error)
}

pub fn scan_mod_dir_with_mode(
    mod_root: &Path,
    mismatch_mode: NameMismatchMode,
) -> Result<LoadedMods, ModLoadError>;
```

### 10.3 `apply_mods_to_asset_server` `[existing]`

Unchanged.

## 11. `crates/engine-core/src/mod_entities.rs` (modified)

### 11.1 `spawn_mod_entities_v2` `[NEW]`

```rust
/// Spawn ECS entities per mod asset, using per-asset config from
/// the manifest's `entities: Vec<ModEntitySpec>` when present,
/// falling back to `ModEntityConfig` defaults.
pub fn spawn_mod_entities_v2(
    world: &mut World,
    loaded: &LoadedMods,
    config: &ModEntityConfig,
) -> Result<SpawnedModEntities, ModEntityError>;
```

### 11.2 `despawn_mod_entities_by_name` `[NEW]`

```rust
/// Despawn all entities whose `SpawnedEntity.mod_name == name`.
/// Returns the number of entities despawned.
pub fn despawn_mod_entities_by_name(
    world: &mut World,
    mod_name: &str,
) -> usize;
```

## 12. `crates/asset-pipe/src/lib.rs` (modified)

### 12.1 `AssetServer::resolve_path` `[modified — BREAKING]`

```rust
impl AssetServer {
    /// Resolve a path through the overlay.
    /// Returns `Err(AssetError::NotFound)` if neither the overlay
    /// nor the base path provides a file.
    pub fn resolve_path(&self, path: &str) -> Result<PathBuf, AssetError>;
}
```

**Breaking change**: callers must update.

## 13. `crates/engine-core/src/main.rs` (modified) — Phase D.3

### 13.1 New args `[modified]`

```rust
/// Old: --mod-dir <path>
/// New: --mod-dirs <comma-separated paths>
#[arg(long, value_delimiter = ',', default_values_t = Vec::<PathBuf>::new())]
mod_dirs: Vec<PathBuf>,
```

### 13.2 New flow `[modified]`

```rust
// 1. Discover mods across all roots
let manifests = mod_loader::discover_mods(&args.mod_dirs)?;

// 2. Resolve dependencies
let mod_set = mod_loader::resolve_dependencies(manifests)?;

// 3. Resolve conflicts (skip both + warn)
let conflicts = mod_loader::resolve_conflicts(&mod_set.manifests);
let manifests_no_conflict: Vec<_> = mod_set.manifests
    .into_iter()
    .filter(|m| {
        let in_conflict = conflicts.iter().any(|c| c.a == m.name || c.b == m.name);
        if in_conflict {
            tracing::warn!("skipping mod '{}' due to conflict", m.name);
        }
        !in_conflict
    })
    .collect();

// 4. Build overlay
let overlay = AssetOverlay::build(&manifests_no_conflict, base, None);

// 5. Apply + spawn entities
let loaded = LoadedMods {
    manifests: manifests_no_conflict,
    overlay: overlay.clone(),
    mod_dirs: ...,
};
let spawned = spawn_mod_entities_v2(world, &loaded, &ModEntityConfig::default())?;

tracing::info!(
    "loaded {} mod(s), {} override(s), {} conflict(s)",
    loaded.len(), override_count, conflicts.len()
);
```

## 14. Migration compatibility

| Existing | New | Compat? |
|----------|-----|---------|
| `ModManifest { name, version, ... }` (old) | adds `id`, `enabled`, `min_engine_version`, `conflicts`, `entities`; `version` becomes `semver::Version` | ✓ via serde `deserialize_with` for `version` and `#[serde(default)]` for new fields |
| `assets: Vec<String>` | unchanged | ✓ |
| `dependencies: Vec<String>` | unchanged | ✓ (now enforced) |
| `config: HashMap<String, Value>` | unchanged in struct; now exposed via `ModConfig::get` | ✓ |
| `AssetOverlay::build(manifests, base_dir)` | adds optional `filter` param; old call still works (filter = None) | ✓ |
| `scan_mod_dir(path)` | new `mismatch_mode` param default = Error; old call still works | ✓ |
| `resolve_asset(overlay, path, base)` | **BREAKING**: `PathBuf` → `Result<PathBuf, ModError>` | ✗ — callers must update |
| `AssetServer::resolve_path(path)` | **BREAKING**: `PathBuf` → `Result<PathBuf, AssetError>` | ✗ — callers must update |
| `scan_mod_dir` (mod_loading.rs) | signature stable; new variant `scan_mod_dir_with_mode` | ✓ |
| 18 existing tests in mod_loading + mod_entities | unchanged | ✓ |
| `rend3::renderer::DEFAULT_CUBE_HANDLE` placeholder | unchanged | ✓ |
| `--mod-dir` CLI arg | replaced by `--mod-dirs` (plural) | ⚠ — CLI change, not API |

## 15. Error types summary

| New variant | Phase | Source |
|-------------|-------|--------|
| `ModError::MissingDeps(Vec<String>)` | A.3 | `resolve_dependencies` |
| `ModError::DependencyCycle(Vec<String>)` | A.3 | `resolve_dependencies` |
| `ModError::UuidWriteback { path, source }` | B.6 | `ModManifest::from_file` |
| `ModError::AssetNotFound(String)` | C.1 | `resolve_asset` |
| `ModError::NameMismatchWarn { ... }` | C.2 | `scan_mod_dir_with_mode` |
| `ModError::ConfigKeyMissing(String)` | C.4 | `ModConfig::get` |
| `ModError::ConfigParse(String, String)` | C.4 | `ModConfig::get` |

## 16. Wire format (no changes)

No network protocol for mods. Mods are local files. The rollback
subsystem (separate spec) syncs the resulting `Transform` /
`MeshRef` components across peers.
