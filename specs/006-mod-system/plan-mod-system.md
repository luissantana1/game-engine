# Implementation Plan: Mod System Overhaul

**Date**: 2026-06-24
**Spec**: [spec-mod-system.md](spec-mod-system.md)
**Contract**: [contracts/mod-loader-interface.md](contracts/mod-loader-interface.md)

## Goal

Bring `crates/mod-loader` from "loads assets, no enforcement" to
"production-grade mod loader v1" with dependency resolution,
enable/disable, multi-root discovery, per-asset entity config,
conflict detection, UUID mod IDs, semver version checks, and a wired
`mod_config` system.

The plan covers **18 sub-steps across 4 phases** (~2-3 days). Hot-reload
was originally in this plan but has been deferred to a later spec
(deferred 2026-06-24 per resolved decision B.3).

## Resolved design decisions

| # | Decision | Implication |
|---|----------|-------------|
| B.3 | Hot-reload **DEFERRED** to a later spec | Out of scope for this refactor; will return in a `specs/007-mod-hot-reload/` (or similar) |
| B.5 | Conflict policy: **skip both, warn loudly** | Safest default; user can disable one and reload |
| B.6 | Mod UUID: **auto-generate + write back to mod.json** | First load assigns UUID v4 and persists; subsequent loads read it back |
| C.4 | `ModManifest.config` field: **wire to a `mod_config.rs` module** | `ModConfig::get<T: DeserializeOwned>(name, key) -> Result<T, ModError>` |
| ~~B.3~~ | ~~Hot-reload async?~~ | N/A — deferred |
| ~~B.6~~ | ~~UUID auto vs in-memory~~ | Auto + writeback (resolved) |
| ~~B.5~~ | ~~Conflict policy variants~~ | Skip both (resolved) |
| ~~C.4~~ | ~~Wire or remove config~~ | Wire (resolved) |

## Current state (what works today)

✓ `ModManifest` (name, version, author, description, priority, assets,
  dependencies, config) — parsed with serde, `ModManifest::from_file` /
  `ModManifest::from_json`.
✓ `AssetOverlay::build` — priority-sorted, deduped by asset_path;
  highest priority wins.
✓ `resolve_asset` — walks overlay in reverse, falls back to base;
  rejects `..` and `\\` in asset paths.
✓ `AssetServer` — `set_mod_overlay`, `resolve_path`, `register_asset`,
  `get_asset`.
✓ `scan_mod_dir(mod_root)` — reads mod root, enforces dir_name ==
  manifest.name, returns `LoadedMods { manifests, overlay, mod_dirs }`.
✓ `spawn_mod_entities(world, &LoadedMods, &ModEntityConfig)` — creates
  rollback-aware `Transform + MeshRef` entities; uses
  `DEFAULT_CUBE_HANDLE` as placeholder.
✓ 18 unit tests (9 in `mod_loading`, 9 in `mod_entities`); asset-pipe
  has 2 mod-overlay tests.

## Gaps vs the plan

| # | Gap | Phase | Effort |
|---|-----|-------|--------|
| 1 | `read_dir` order is OS-dependent (rollback desync risk) | A.1 | XS |
| 2 | No `enabled` field, no enable/disable API | A.2 | S |
| 3 | `dependencies: Vec<String>` parsed but never enforced | A.3 | S |
| 4 | `version: String` is opaque (no semver, no min_engine_version) | A.4 | S |
| 5 | Overlay dedup is silent (no logging) | A.5 | XS |
| 6 | `scan_mod_dir` takes a single path (no multi-root) | B.1 | M |
| 7 | Mod entities use global config (no per-asset transform/color) | B.2 | S |
| 8 | ~~No hot-reload API~~ DEFERRED | ~~B.3~~ | — |
| 9 | No way to despawn entities from one mod | B.4 | S |
| 10 | No conflict declarations | B.5 | S |
| 11 | No mod UUID (rename-unsafe) | B.6 | S |
| 12 | `resolve_asset` returns non-existent path for missing assets | C.1 | XS |
| 13 | Name mismatch is a hard error (no warn mode) | C.2 | XS |
| 14 | `mod-loader/Cargo.toml` lacks `publish = false` | C.3 | XS |
| 15 | `ModManifest.config` is parsed but unread | C.4 | S |
| 16 | Missing tests for new features | D.1 | M |
| 17 | No end-to-end integration test | D.2 | S |
| 18 | `main.rs` doesn't wire new args | D.3 | S |

**Effort scale**: XS = < 30 min, S = 30 min – 2 hr, M = 2 – 4 hr, L = 4+ hr

## Implementation phases

### Phase A: Critical correctness (M, 5 sub-steps)

**Goal**: Fix correctness gaps that currently allow rollback desyncs
and silent mod failures.

1. **A.1** — In `scan_mod_dir`, sort manifests by
   `(priority DESC, name ASC)` before returning. Use
   `manifests.sort_by_key(|m| std::cmp::Reverse((m.priority, m.name)))`
   or equivalent. Add a test verifying the sort is stable.
2. **A.2** — Add `enabled: bool` (default `true`) to `ModManifest`.
   New `ModFilter` struct with `enable(name)`, `disable(name)`,
   `is_enabled(name)`. `AssetOverlay::build` filters out disabled
   mods. Add tests for enable/disable + filter on overlay.
3. **A.3** — New `ModSet::resolve_dependencies(manifests) ->
   Result<Vec<ModManifest>, ModDependencyError>`. Topological sort.
   Returns error listing missing deps; detects cycles via DFS.
   `ModDependencyError { Missing(Vec<String>), Cycle(Vec<String>) }`.
4. **A.4** — Add `semver` and `uuid` deps to `mod-loader/Cargo.toml`.
   Replace `version: String` with `version: semver::Version` (use
   `#[serde(deserialize_with = ...)]`). Add `min_engine_version:
   Option<semver::Version>` and `id: Uuid` fields. At load time, check
   `min_engine_version <= CURRENT_ENGINE_VERSION` (a const in
   mod-loader).
5. **A.5** — In `AssetOverlay::build`, when `dedup_by` removes an
   entry, log `tracing::info!("mod '{}' overrode mod '{}' for asset
   '{}'")`. Add test verifying the log is emitted.

### Phase B: Important features (M-L, 5 sub-steps)

**Goal**: Add the features modders actually need for a usable mod
ecosystem.

1. **B.1** — New `discover_mods(roots: &[PathBuf]) -> Vec<ModManifest>`.
   Walks each root in order, collects manifests. Each root is a
   priority group (mod priority is per-root). Replace
   `scan_mod_dir` calls in `engine-core/src/main.rs` with
   `discover_mods`. Add tests for multi-root + priority groups.
2. **B.2** — Add `entities: Vec<ModEntitySpec>` to `ModManifest`:
   ```rust
   pub struct ModEntitySpec {
       pub asset: String,
       pub position: [f32; 3],
       pub rotation: [f32; 4],   // quaternion [x,y,z,w]
       pub scale: [f32; 3],
       pub base_color: [f32; 4],
   }
   ```
   `spawn_mod_entities` uses per-asset config from manifest; falls
   back to `ModEntityConfig` defaults if `entities` is empty. Add tests.
3. **B.4** — New `despawn_mod_entities_by_name(world, mod_name) -> usize`
   in `engine-core/src/mod_entities.rs`. Walks entities with
   `SpawnedEntity.mod_name == name`, despawns them. Returns count.
   Add test.
4. **B.5** — Add `conflicts: Vec<String>` to `ModManifest`. New
   `resolve_conflicts(manifests) -> Vec<ConflictPair>` where
   `ConflictPair { a: String, b: String }`. `discover_mods` (or a
   wrapper) skips both mods in each pair and logs
   `tracing::warn!`. Add test.
5. **B.6** — When loading a manifest, if `id` field is missing,
   generate a Uuid v4, write back to `mod.json` (atomic write via
   `tempfile` + rename). Use `uuid = { version = "1", features =
   ["v4"] }`. Add test verifying the writeback.

### Phase C: Bug fixes + mod_config (S, 5 sub-steps)

**Goal**: Clean up latent issues and wire the previously-unused
`config` field.

1. **C.1** — Change `resolve_asset` signature to return
   `Result<PathBuf, ModError>`. Add `ModError::AssetNotFound(path)`.
   Update `AssetServer::resolve_path` to propagate. Update existing
   tests.
2. **C.2** — Add `NameMismatchMode` enum (`Error`, `Warn`) to
   `scan_mod_dir`. Default `Error` (current behavior). Test both modes.
3. **C.3** — Add `publish = false` to `crates/mod-loader/Cargo.toml`.
4. **C.4** — New `crates/mod-loader/src/config.rs`:
   ```rust
   pub struct ModConfig;
   impl ModConfig {
       pub fn get<T: serde::de::DeserializeOwned>(
           manifest: &ModManifest,
           key: &str,
       ) -> Result<T, ModError>;
   }
   ```
   Returns `ModError::ConfigKeyMissing` if key not present, or
   `ModError::ConfigParse` if deserialization fails. Add tests.
5. **C.5** — Update `crates/mod-loader/src/lib.rs` to declare new
   modules (`config`, `filter`, `deps`). Update `mod_loading.rs` to
   re-export new types. Verify `cargo build` and `cargo test`.

### Phase D: Tests + integration (M, 3 sub-steps)

**Goal**: Prove the new system works end-to-end and is wired into
the main binary.

1. **D.1** — Add ~15 new unit tests across the new modules:
   - Sort stability (A.1)
   - Enable/disable + filter on overlay (A.2)
   - Deps: missing, cycle, valid chain (A.3)
   - Semver parse + min_engine_version (A.4)
   - Log override (A.5)
   - Multi-root + priority groups (B.1)
   - Per-asset entity config (B.2)
   - Mod-scope despawn (B.4)
   - Conflict skip + warn (B.5)
   - UUID writeback (B.6)
   - ModConfig get/missing/parse (C.4)
   - `resolve_asset` NotFound (C.1)
   - Name mismatch modes (C.2)
2. **D.2** — Integration test in `crates/mod-loader/tests/`:
   - 3 mods: one overrides another, one is disabled, one has
     missing dep.
   - Run full pipeline: `discover_mods` → `resolve_dependencies` →
     `resolve_conflicts` → `build_overlay` → `spawn_mod_entities`.
   - Verify world state: 1 entity from the override mod, 0 from
     the disabled mod, 0 from the missing-dep mod.
3. **D.3** — Update `crates/engine-core/src/main.rs`:
   - Replace `--mod-dir` with `--mod-dirs` (comma-separated list).
   - Call `discover_mods`, then `resolve_dependencies`, then
     `resolve_conflicts`, then `build_overlay`.
   - Log a summary: "loaded N mod(s), M override(s), K conflict(s)".
   - On missing deps, exit with non-zero (don't fail-soft here).

## Order of execution

1. Phase A (correctness) — must be first; fixes that affect all later work
2. Phase B (features) — build on Phase A's foundations
3. Phase C (bug fixes + mod_config) — independent of B; can interleave
4. Phase D (tests + integration) — depends on all of A, B, C

Phases B and C can be done in parallel by a single implementer
(commit C.4 before B.6 if mod_config needs UUID access — but it
doesn't, so order doesn't matter).

## Estimated total effort

| Phase | Effort | Sub-steps |
|-------|--------|-----------|
| A — Critical | M | 5 |
| B — Important | M-L | 5 |
| C — Bugs + mod_config | S | 5 |
| D — Tests + integration | M | 3 |
| **Total** | **~2-3 days** | **18 sub-steps** |

## Per-step workflow (matches user preference)

For each sub-step:
1. **build** — `cargo build` to verify compilation
2. **debug output** — show relevant output
3. **fix if needed** — address any errors
4. **test** — wait for user to test
5. **commit + push** — on user "yes"

For doc-only steps (no code change): skip the build/test steps,
go straight to commit + push.

## Out of scope (deferred to other specs)

- **Hot-reload** (`mod_loader.reload()`) — was originally B.3, now
  deferred (per resolved decision B.3). Future spec
  `specs/007-mod-hot-reload/` or similar.
- **WASM mod runtime** — sandboxed mod execution; big design
  surface (host API, capability model, performance).
- **Workshop HTTP integration** — needs a mod repository +
  download protocol; separate concern.
- **Scriptable entry points** — `on_load` / `on_unload` / `on_tick`
  callbacks. Needs trait design + dispatch.
- **File watcher** (`notify` crate) — auto-reload on file changes.
  Layers on top of hot-reload.
- **Manifest inheritance** (`extends: "base-mod"`) — edge case,
  most mods won't need it.
- **DLC mod type** — needs business model first.
- **Signature / integrity verification** — needs key distribution
  story.
- **Tags / categories** — small feature, can land with hot-reload.

## Risks

| Risk | Likelihood | Impact | Mitigation |
|------|-----------|--------|------------|
| Semver `version` change breaks `version: String` serde | M | M | Provide `version_raw: String` field with custom deserialize that parses to `Version`; `version: Version` accessor |
| UUID writeback on first load mutates mod.json | M | M | Make optional via `--assign-ids` flag (default off for first load; can be flipped to default-on after a release cycle) |
| Multi-root priority groups semantics unclear | L | M | Document priority groups: roots are ordered; mod priority is per-root. Add example in `quickstart.md` |
| Dependency cycle on large mod sets | L | L | Hand-rolled DFS is O(V+E); small N (< 100 mods), fine |
| `resolve_asset` signature change breaks callers | L | M | Update all call sites; existing 2 tests verify overlay path still works |
| New `entities: Vec<ModEntitySpec>` conflicts with existing `assets: Vec<String>` semantics | L | M | Document: `assets` is for "files this mod provides"; `entities` is for "ECS entities to spawn at load". Different concerns. |
| Semver upgrade changes lockfile | L | L | Lockfile updates are automatic; verify `cargo build` clean |

## Resolved questions (decided 2026-06-24)

1. **Q: C.4 — wire or remove `config`?** A: Wire to `mod_config.rs`.
2. **Q: B.6 — auto-assign UUID?** A: Auto-generate + write back to mod.json.
3. **Q: B.5 — conflict policy?** A: Skip both, warn loudly.
4. **Q: B.3 — hot-reload sync/async/defer?** A: Defer to later spec.

## References

- [Source spec](spec-mod-system.md)
- [Contract](contracts/mod-loader-interface.md)
- `crates/mod-loader/src/{manifest,overlay,resolver,error}.rs` — current
- `crates/engine-core/src/{mod_loading,mod_entities}.rs` — current
- `crates/asset-pipe/src/lib.rs` — `AssetServer` consumer
- `crates/mod-loader/Cargo.toml` — current
- `specs/001-rollback-netcode-engine/contracts/mod-loader-interface.md` — old mod-loader contract (v1)
