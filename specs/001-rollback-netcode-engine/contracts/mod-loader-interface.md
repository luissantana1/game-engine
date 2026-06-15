# Mod Loader Interface (mod-loader crate)

## Public API Surface

```rust
/// Discover mods in the configured directories.
pub fn discover_mods(root_dirs: &[PathBuf]) -> Vec<ModManifest>;

/// Build a priority-sorted asset overlay from discovered mods.
pub fn build_overlay(manifests: &[ModManifest]) -> AssetOverlay;

/// Resolve an asset path through the overlay.
/// Returns the path to the highest-priority mod's version,
/// or the base path if no mod overrides it.
pub fn resolve_asset(overlay: &AssetOverlay, path: &str) -> PathBuf;

/// Reload the overlay (hot-reload mods without restart).
pub fn reload_overlay(&mut self) -> Result<(), ModError>;
```

## Key Types

```rust
pub struct ModManifest {
    pub name: String,
    pub version: String,
    pub author: Option<String>,
    pub description: Option<String>,
    pub priority: u32,
    pub assets: Vec<String>,   // asset paths this mod provides
    pub dependencies: Vec<String>,
    pub config: HashMap<String, Value>,
}

pub struct AssetOverlay {
    pub entries: Vec<OverlayEntry>,
}

pub struct OverlayEntry {
    pub asset_path: String,
    pub source: OverlaySource,
    pub priority: u32,
}

pub enum OverlaySource {
    BaseGame,
    Mod { name: String, directory: PathBuf },
}
```

## Manifest Schema (mod.json)

```json
{
  "name": "my-weapon-pack",
  "version": "1.0.0",
  "author": "ModderName",
  "description": "Adds 10 new weapon models",
  "priority": 100,
  "assets": [
    "weapons/sword.gltf",
    "weapons/sword_texture.png"
  ],
  "dependencies": [],
  "config": {
    "weapon_damage_multiplier": 1.5
  }
}
```
