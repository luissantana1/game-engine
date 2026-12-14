# Spec: Mod System Overhaul

**Date**: 2026-06-24
**Plan**: [plan-mod-system.md](plan-mod-system.md)
**Contract**: [contracts/mod-loader-interface.md](contracts/mod-loader-interface.md)
**Status**: Partially implemented (reconciled 2026-12-13 against
`plan-mod-system.md`). Done: A.1 sorted scan, A.2 `enabled` + `ModFilter`,
A.3 dependency resolution (`deps.rs`), A.4 semver / `min_engine_version`,
B.5 `conflicts`, C.3 `publish = false`. Not done:
A.5 overlay dedup logging, B.4 despawn by mod, B.1 multi-root `discover_mods`, B.2 per-asset
`entities` specs, C.2 `NameMismatchMode`, C.4 `config.rs` (mod_config).

## Overview

A production-grade mod loader for the game engine. Mods are directories
on disk containing a `mod.json` manifest + asset files. The loader
discovers mods from one or more roots, resolves dependencies, filters
disabled/conflicting mods, builds a priority-sorted asset overlay, and
spawns ECS entities for any per-asset entity specs.

This spec supersedes the v1 mod-loader contract in
`specs/001-rollback-netcode-engine/contracts/mod-loader-interface.md`
(the types and methods there are kept; new types and methods are
added).

## Resolved design decisions

| # | Decision | Implication |
|---|----------|-------------|
| B.3 | Hot-reload **DEFERRED** | No `mod_loader.reload()` API in this spec |
| B.5 | Conflict policy: **skip both, warn loudly** | `resolve_conflicts` returns pairs; caller filters + logs |
| B.6 | UUID: **auto-generate + write back to mod.json** | First load mutates the file; opt-out via `--no-assign-ids` flag |
| C.4 | `config` field: **wire to `mod_config.rs`** | `ModConfig::get<T>` typed accessor |
| Manifest v2 | **additive, all new fields default** | Existing mod.json files work unchanged |
| Resolution order | **roots → per-root priority → deps → enable filter → conflict filter** | Deterministic across runs |

## Scope

### In scope (18 sub-steps across 4 phases)

- **Phase A (correctness)**: deterministic sort, `enabled` + `ModFilter`,
  dependency resolution, semver + `min_engine_version`, override logging.
- **Phase B (features)**: multi-root discovery, per-asset entity config,
  mod-scope despawn, conflict declarations, UUID writeback.
- **Phase C (cleanup)**: `resolve_asset` error path, name mismatch mode,
  `publish = false`, `mod_config` module, module wiring.
- **Phase D (tests + integration)**: ~15 new unit tests, end-to-end
  integration test, `main.rs` wiring.

### Out of scope (deferred to other specs)

- **Hot-reload** (deferred from this spec; see resolved decision B.3)
- WASM mod runtime
- Workshop HTTP integration
- Scriptable entry points (`on_load` / `on_unload` / `on_tick`)
- File watcher
- Manifest inheritance (`extends`)
- DLC mod type
- Signature / integrity verification
- Tags / categories

## Manifest schema (v2)

```json
{
  "name": "weapon-pack",
  "version": "2.1.0",
  "id": "550e8400-e29b-41d4-a716-446655440000",
  "author": "Modder",
  "description": "Adds 10 new weapon models",
  "priority": 100,
  "enabled": true,
  "min_engine_version": "0.1.0",
  "assets": [
    "weapons/sword.gltf",
    "weapons/sword_texture.png"
  ],
  "entities": [
    {
      "asset": "weapons/sword.gltf",
      "position": [0.0, 0.5, 0.0],
      "rotation": [0.0, 0.0, 0.0, 1.0],
      "scale": [1.0, 1.0, 1.0],
      "base_color": [0.8, 0.8, 0.8, 1.0]
    }
  ],
  "dependencies": ["core-lib"],
  "conflicts": [],
  "config": {
    "weapon_damage_multiplier": 1.5
  }
}
```

### Field reference

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `name` | `String` | required | Mod's display name. Must match the directory name. |
| `version` | `semver::Version` | required | Mod's version (e.g., `"2.1.0"`). |
| `id` | `Uuid` (string) | auto-assigned on first load | Unique identifier (UUID v4). Used in save data, replay, hot-reload. |
| `author` | `Option<String>` | `None` | Author name. |
| `description` | `Option<String>` | `None` | Short description. |
| `priority` | `u32` | `0` | Higher priority wins on asset conflicts. |
| `enabled` | `bool` | `true` | If false, mod is skipped during scan. |
| `min_engine_version` | `Option<Version>` | `None` | Minimum engine version required. |
| `assets` | `Vec<String>` | `[]` | Asset paths this mod provides (forward-slash relative). |
| `entities` | `Vec<ModEntitySpec>` | `[]` | ECS entities to spawn at load (Phase B.2). |
| `dependencies` | `Vec<String>` | `[]` | Mod names this mod requires (Phase A.3). |
| `conflicts` | `Vec<String>` | `[]` | Mod names this mod conflicts with (Phase B.5). |
| `config` | `HashMap<String, Value>` | `{}` | Arbitrary JSON for gameplay (Phase C.4). |

## Multi-root layout convention

```text
my-mods/                        # root 0 (e.g., base game mods)
├── weapon-pack/
│   ├── mod.json
│   ├── weapons/
│   │   ├── sword.gltf
│   │   └── sword_texture.png
│   └── entities/...
my-workshop/                    # root 1 (e.g., user workshop)
├── hud-overhaul/
│   └── mod.json
└── ...
```

Multiple roots are passed as a list:
`--mod-dirs my-mods,my-workshop`. Roots are ordered; earlier roots
have higher priority as a group (mods from root 0 can override mods
from root 1 even at lower per-mod priority — see Resolution order).

## Resolution order

When `discover_mods(&[roots])` is called, mods are processed in this
order:

1. **Root ordering**: Roots are processed in the order given. Earlier
   roots win on asset conflicts (mod-priority tiebreaker within a
   root).
2. **Per-mod priority**: Within a root, higher `priority` wins.
3. **Dependency order**: Mods are topologically sorted so that a
   mod's dependencies are loaded before the mod itself. Cycles are
   an error.
4. **Enable filter**: Mods with `enabled == false` are filtered out.
5. **Conflict filter**: Pairs in the `conflicts` list are removed
   (both mods skipped) and a `tracing::warn!` is logged.
6. **Asset overlay**: The remaining mods' assets are built into an
   `AssetOverlay`, with overrides logged.

## Lifecycle

```
   discover_mods(&[roots])
              │
              ▼
   parse all mod.json files
              │
              ▼
   resolve_dependencies()      ──► error if missing/cycle
              │
              ▼
   filter disabled mods
              │
              ▼
   resolve_conflicts()          ──► warning + skip both
              │
              ▼
   build_overlay()              ──► logs overrides
              │
              ▼
   spawn_mod_entities(world)    ──► reads entities: Vec<ModEntitySpec>
              │
              ▼
   (deferred) reload()          ──► Phase 7 mod system spec
```

## Failure modes

| Failure | Detection | Recovery |
|---------|-----------|----------|
| Manifest has invalid JSON | `serde_json::from_str` error | Error: skip mod, log error, continue with other mods |
| Manifest has missing required field | `serde` requires `name`, `version` | Error: skip mod |
| `min_engine_version` > current | Compare at load | Error: skip mod (with reason) |
| Dependency not found | `resolve_dependencies` | Error: list missing mods, abort (don't fail-soft) |
| Dependency cycle | DFS in `resolve_dependencies` | Error: list cycle path, abort |
| Two mods conflict | `resolve_conflicts` | Skip both + warn |
| `name` in mod.json != directory name | `scan_mod_dir` | Configurable: error (default) or warn |
| Asset path traversal (`..` or `\\`) | `validate_path` | Error at overlay build |
| Asset file not found | `resolve_asset` returns `Err(AssetNotFound)` | Caller handles; `AssetServer::load_mesh` returns `NotFound` |
| UUID writeback fails (read-only filesystem) | `std::fs::write` returns error | Log warning; mod loads with in-memory UUID (session-stable only) |

## Public API

### `mod-loader` crate

```rust
// === Phase A additions ===
pub struct ModSet { pub manifests: Vec<ModManifest> }

pub struct ModFilter { /* internal HashSet<String> */ }
impl ModFilter {
    pub fn new() -> Self;
    pub fn enable(&mut self, name: &str);
    pub fn disable(&mut self, name: &str);
    pub fn is_enabled(&self, name: &str) -> bool;
}

#[derive(Error, Debug)]
pub enum ModDependencyError {
    #[error("missing dependencies: {0:?}")]
    Missing(Vec<String>),
    #[error("dependency cycle: {0:?}")]
    Cycle(Vec<String>),
}

pub fn resolve_dependencies(
    manifests: Vec<ModManifest>,
) -> Result<ModSet, ModDependencyError>;

// === Phase B additions ===
pub fn discover_mods(roots: &[PathBuf]) -> Result<Vec<ModManifest>, ModLoadError>;

pub struct ConflictPair { pub a: String, pub b: String }
pub fn resolve_conflicts(manifests: &[ModManifest]) -> Vec<ConflictPair>;

pub struct ModEntitySpec {
    pub asset: String,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub base_color: [f32; 4],
}

// === Phase C additions ===
pub enum NameMismatchMode { Error, Warn }
pub fn scan_mod_dir_with_mode(
    mod_root: &Path,
    mode: NameMismatchMode,
) -> Result<LoadedMods, ModLoadError>;

pub struct ModConfig;
impl ModConfig {
    pub fn get<T: DeserializeOwned>(
        manifest: &ModManifest,
        key: &str,
    ) -> Result<T, ModError>;
}

#[derive(Error, Debug)]
pub enum ModError {
    // ... existing variants ...
    #[error("config key not found: {0}")]
    ConfigKeyMissing(String),
    #[error("config key '{0}' parse error: {1}")]
    ConfigParse(String, String),
    #[error("asset not found: {0}")]
    AssetNotFound(String),
    #[error("name mismatch (mode=warn): dir='{dir}', manifest='{manifest}'")]
    NameMismatchWarn { dir: String, manifest: String },
    #[error("UUID writeback failed: {0}")]
    UuidWriteback(String),
}
```

### `engine-core` additions

```rust
// In mod_entities.rs
pub fn despawn_mod_entities_by_name(
    world: &mut World,
    mod_name: &str,
) -> usize;

pub fn spawn_mod_entities_v2(
    world: &mut World,
    loaded: &LoadedMods,
    config: &ModEntityConfig,
) -> Result<SpawnedModEntities, ModEntityError>;
```

## Data model

```
   ┌──────────────────┐
   │ ModManifest (v2) │  Asset: mod.json
   │  - name          │  parsed with serde
   │  - version       │  (semver)
   │  - id            │  (Uuid, auto-assigned)
   │  - enabled       │  (bool, default true)
   │  - min_engine_ver│  (Option<Version>)
   │  - assets        │  (Vec<String>)
   │  - entities      │  (Vec<ModEntitySpec>)
   │  - dependencies  │  (Vec<String>)
   │  - conflicts     │  (Vec<String>)
   │  - config        │  (HashMap<String, Value>)
   │  - priority      │  (u32)
   └────────┬─────────┘
            │ 1
            ▼
   ┌──────────────────┐
   │ ModSet           │  Resolved set (deps sorted, filtered)
   │  - manifests     │  (Vec<ModManifest>)
   └────────┬─────────┘
            │ 1
            ▼
   ┌──────────────────┐       ┌──────────────────┐
   │ AssetOverlay     │       │ SpawnedEntities  │
   │  - entries       │       │  (ECS)           │
   └──────────────────┘       │  - Transform     │
                              │  - MeshRef       │
                              └──────────────────┘
```

## Wire format (no changes)

There is no network protocol for mods. Mods are local files.
The rollback subsystem (separate spec) syncs the resulting
`Transform` / `MeshRef` components across peers, not the mod
manifests themselves.

## Acceptance criteria

- [ ] Phase A.1 — deterministic sort in `scan_mod_dir` (test verifies)
- [ ] Phase A.2 — `enabled` field + `ModFilter` (3+ tests)
- [ ] Phase A.3 — `resolve_dependencies` (3+ tests: missing, cycle, valid)
- [ ] Phase A.4 — `semver::Version` + `min_engine_version` check (2+ tests)
- [ ] Phase A.5 — override logging (1 test)
- [ ] Phase B.1 — `discover_mods(&[roots])` (3+ tests)
- [ ] Phase B.2 — `entities: Vec<ModEntitySpec>` (2+ tests)
- [ ] Phase B.4 — `despawn_mod_entities_by_name` (2+ tests)
- [ ] Phase B.5 — `conflicts` + skip-both + warn (2+ tests)
- [ ] Phase B.6 — UUID auto-assign + writeback (2+ tests)
- [ ] Phase C.1 — `resolve_asset` returns `Result` (2+ tests)
- [ ] Phase C.2 — `NameMismatchMode` (2+ tests)
- [ ] Phase C.3 — `publish = false` set
- [ ] Phase C.4 — `ModConfig::get<T>` (3+ tests: present, missing, parse)
- [ ] Phase C.5 — module wiring
- [ ] Phase D.1 — ~15 new unit tests
- [ ] Phase D.2 — integration test passes
- [ ] Phase D.3 — `main.rs` wires new args
- [ ] All 18 existing tests still pass (backward compat)
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` clean
- [ ] `cargo test --workspace` 100% pass rate
- [ ] `cargo run --bin engine-core -- --mod-dirs ./test-mods` smoke test

## Test plan

### Phase A
- `test_scan_sorts_manifests_by_priority_then_name`
- `test_enabled_false_mod_excluded_from_overlay`
- `test_mod_filter_enable_disable`
- `test_resolve_dependencies_missing_returns_error`
- `test_resolve_dependencies_cycle_returns_error`
- `test_resolve_dependencies_valid_chain`
- `test_min_engine_version_too_high_skips_mod`
- `test_semver_version_parsed_from_string`
- `test_override_logged_on_dedup`

### Phase B
- `test_discover_mods_multiple_roots`
- `test_discover_mods_root_priority_group`
- `test_per_asset_entity_config_used_when_present`
- `test_per_asset_entity_config_falls_back_to_global`
- `test_despawn_mod_entities_by_name`
- `test_despawn_nonexistent_mod_returns_zero`
- `test_conflict_pair_detected`
- `test_conflict_pair_skipped_with_warn`
- `test_uuid_auto_assigned_on_first_load`
- `test_uuid_persists_across_reloads`

### Phase C
- `test_resolve_asset_not_found_returns_error`
- `test_name_mismatch_mode_error`
- `test_name_mismatch_mode_warn`
- `test_mod_config_get_present_key`
- `test_mod_config_get_missing_key`
- `test_mod_config_get_wrong_type`

### Phase D
- `test_integration_three_mods_full_pipeline`
- `test_main_args_parsing_multi_root`

## Migration compatibility

| Existing | New | Compat? |
|----------|-----|---------|
| `ModManifest { name, version, author, ... }` | adds `id`, `enabled`, `min_engine_version`, `conflicts`, `entities` | ✓ (new fields have defaults; `version` becomes `semver::Version` — handled by serde with `deserialize_with`) |
| `assets: Vec<String>` | unchanged | ✓ |
| `dependencies: Vec<String>` | unchanged in struct; now enforced | ✓ (mods without deps still work) |
| `config: HashMap<String, Value>` | unchanged in struct; now exposed via `ModConfig::get` | ✓ |
| `AssetOverlay::build` | sorts by `(priority DESC, name ASC)`, logs overrides | ✓ (existing tests should still pass) |
| `scan_mod_dir` | signature unchanged (returns same `LoadedMods`); new `scan_mod_dir_with_mode` for configurable mismatch handling | ✓ |
| `resolve_asset` | signature changes: `PathBuf` → `Result<PathBuf, ModError>` | **breaking**: callers must `.unwrap()` or handle `Err` |
| `AssetServer::resolve_path` | signature changes: `PathBuf` → `Result<PathBuf, AssetError>` | **breaking**: callers updated |
| 18 existing tests | unchanged | ✓ (some need minor updates for `Result` propagation) |
