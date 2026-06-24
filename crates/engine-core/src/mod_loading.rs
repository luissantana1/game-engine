//! Mod loading for engine-core.
//!
//! Scans a mod directory for subdirectories containing `mod.json` manifests,
//! parses them, and builds an `AssetOverlay` suitable for the asset server.
//!
//! A mod directory layout looks like:
//! ```text
//! my-mods/
//! ├── weapon-pack/
//! │   ├── mod.json
//! │   ├── weapons/
//! │   │   ├── sword.gltf
//! │   │   └── sword_texture.png
//! ├── npc-pack/
//! │   ├── mod.json
//! │   ├── npcs/
//! │   └── ...
//! ```
//!
//! Each subdirectory of the mod root that contains a `mod.json` is treated
//! as a mod. The mod's `name` field must match the directory name.

use std::path::{Path, PathBuf};

use asset_pipe::AssetServer;
use mod_loader::manifest::ModManifest;
use mod_loader::overlay::AssetOverlay;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ModLoadError {
    #[error("mod directory not found: {0}")]
    DirNotFound(PathBuf),
    #[error("mod directory is not a directory: {0}")]
    NotADirectory(PathBuf),
    #[error("failed to read mod directory {path}: {source}")]
    ReadDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse manifest at {path}: {source}")]
    ParseManifest {
        path: PathBuf,
        #[source]
        source: mod_loader::error::ModError,
    },
    #[error(
        "mod directory name '{dir_name}' does not match manifest name '{manifest_name}' at {path}"
    )]
    NameMismatch {
        dir_name: String,
        manifest_name: String,
        path: PathBuf,
    },
}

/// Result of scanning a mod directory.
pub struct LoadedMods {
    /// All mod manifests found, in the order they appear on disk.
    pub manifests: Vec<ModManifest>,
    /// The asset overlay built from the manifests, sorted by priority.
    pub overlay: AssetOverlay,
    /// Mod directory paths (one per manifest, in the same order as `manifests`).
    pub mod_dirs: Vec<PathBuf>,
}

impl LoadedMods {
    /// Number of mods loaded.
    pub fn len(&self) -> usize {
        self.manifests.len()
    }

    /// True if no mods were loaded.
    pub fn is_empty(&self) -> bool {
        self.manifests.is_empty()
    }

    /// Get a manifest by mod name.
    pub fn manifest_by_name(&self, name: &str) -> Option<&ModManifest> {
        self.manifests.iter().find(|m| m.name == name)
    }
}

/// Scan a mod directory for mod manifests.
///
/// Returns the manifests, the AssetOverlay built from them, and the per-mod
/// directory paths. The mod root should contain subdirectories, each
/// representing one mod. Each subdirectory must contain a `mod.json`
/// file (the manifest) and an optional `assets/` subdirectory containing
/// the actual asset files referenced in the manifest's `assets` list.
///
/// Mod directory naming convention: the subdirectory name must match
/// the `name` field in `mod.json`. This is enforced to prevent confusion
/// about which manifest corresponds to which directory.
pub fn scan_mod_dir(mod_root: &Path) -> Result<LoadedMods, ModLoadError> {
    if !mod_root.exists() {
        return Err(ModLoadError::DirNotFound(mod_root.to_path_buf()));
    }
    if !mod_root.is_dir() {
        return Err(ModLoadError::NotADirectory(mod_root.to_path_buf()));
    }

    let entries = std::fs::read_dir(mod_root)
        .map_err(|e| ModLoadError::ReadDir {
            path: mod_root.to_path_buf(),
            source: e,
        })?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.path())
        .collect::<Vec<_>>();

    let mut parsed: Vec<(ModManifest, PathBuf)> = Vec::new();

    for mod_dir in entries {
        let manifest_path = mod_dir.join("mod.json");
        if !manifest_path.exists() {
            // No mod.json in this subdirectory, skip it.
            continue;
        }
        let manifest =
            ModManifest::from_file(manifest_path.to_str().unwrap_or("")).map_err(|e| {
                ModLoadError::ParseManifest {
                    path: manifest_path.clone(),
                    source: e,
                }
            })?;

        // Enforce naming convention: directory name == manifest name.
        let dir_name = mod_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        if dir_name != manifest.name {
            return Err(ModLoadError::NameMismatch {
                dir_name,
                manifest_name: manifest.name,
                path: mod_dir,
            });
        }

        parsed.push((manifest, mod_dir));
    }

    // Phase A.1: deterministic ordering.
    // Sort by (priority DESC, name ASC) so the returned Vec is
    // stable across OSes (read_dir order is OS-dependent). This
    // prevents rollback desyncs caused by different mod load
    // orders on different machines.
    parsed.sort_by(|a, b| {
        b.0.priority
            .cmp(&a.0.priority)
            .then_with(|| a.0.name.cmp(&b.0.name))
    });

    let (manifests, mod_dirs): (Vec<ModManifest>, Vec<PathBuf>) = parsed.into_iter().unzip();

    let overlay = AssetOverlay::build(&manifests, mod_root, None);
    Ok(LoadedMods {
        manifests,
        overlay,
        mod_dirs,
    })
}

/// Apply a loaded mod overlay to an asset server.
///
/// This is a thin convenience wrapper around `AssetServer::set_mod_overlay`
/// that handles the type plumbing in one place.
pub fn apply_mods_to_asset_server(server: &mut AssetServer, loaded: &LoadedMods) {
    server.set_mod_overlay(loaded.overlay.clone());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn write_mod(dir: &Path, name: &str, assets: &[&str]) {
        write_mod_with_priority(dir, name, assets, 50);
    }

    fn write_mod_with_priority(dir: &Path, name: &str, assets: &[&str], priority: u32) {
        let mod_dir = dir.join(name);
        fs::create_dir_all(&mod_dir).unwrap();
        let manifest = format!(
            r#"{{
                "name": "{}",
                "version": "1.0",
                "priority": {},
                "assets": [{}]
            }}"#,
            name,
            priority,
            assets
                .iter()
                .map(|a| format!("\"{}\"", a))
                .collect::<Vec<_>>()
                .join(", ")
        );
        fs::write(mod_dir.join("mod.json"), manifest).unwrap();
    }

    #[test]
    fn test_scan_empty_dir() {
        let dir = temp_dir();
        let loaded = scan_mod_dir(dir.path()).unwrap();
        assert!(loaded.is_empty());
        assert_eq!(loaded.len(), 0);
    }

    #[test]
    fn test_scan_nonexistent_dir() {
        let dir = temp_dir();
        let missing = dir.path().join("missing");
        let result = scan_mod_dir(&missing);
        assert!(matches!(result, Err(ModLoadError::DirNotFound(_))));
    }

    #[test]
    fn test_scan_file_not_dir() {
        let dir = temp_dir();
        let file_path = dir.path().join("a-file.txt");
        fs::write(&file_path, "x").unwrap();
        let result = scan_mod_dir(&file_path);
        assert!(matches!(result, Err(ModLoadError::NotADirectory(_))));
    }

    #[test]
    fn test_scan_single_mod() {
        let dir = temp_dir();
        write_mod(dir.path(), "weapon-pack", &["weapons/sword.gltf"]);
        let loaded = scan_mod_dir(dir.path()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded.manifests[0].name, "weapon-pack");
        assert_eq!(loaded.manifests[0].assets.len(), 1);
        assert_eq!(loaded.mod_dirs[0], dir.path().join("weapon-pack"));
    }

    #[test]
    fn test_scan_multiple_mods() {
        let dir = temp_dir();
        write_mod(dir.path(), "mod-a", &["a.gltf"]);
        write_mod(dir.path(), "mod-b", &["b.gltf"]);
        write_mod(dir.path(), "mod-c", &["c.gltf"]);
        let loaded = scan_mod_dir(dir.path()).unwrap();
        assert_eq!(loaded.len(), 3);
        let names: Vec<&str> = loaded.manifests.iter().map(|m| m.name.as_str()).collect();
        assert!(names.contains(&"mod-a"));
        assert!(names.contains(&"mod-b"));
        assert!(names.contains(&"mod-c"));
    }

    #[test]
    fn test_scan_skips_dirs_without_mod_json() {
        let dir = temp_dir();
        write_mod(dir.path(), "real-mod", &["x.gltf"]);
        // Create a subdirectory without mod.json
        fs::create_dir_all(dir.path().join("not-a-mod")).unwrap();
        fs::write(
            dir.path().join("not-a-mod").join("readme.txt"),
            "no mod.json here",
        )
        .unwrap();
        let loaded = scan_mod_dir(dir.path()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded.manifests[0].name, "real-mod");
    }

    #[test]
    fn test_scan_rejects_name_mismatch() {
        let dir = temp_dir();
        // Directory name 'foo' but manifest name 'bar'
        let mod_dir = dir.path().join("foo");
        fs::create_dir_all(&mod_dir).unwrap();
        fs::write(
            mod_dir.join("mod.json"),
            r#"{"name": "bar", "version": "1.0"}"#,
        )
        .unwrap();
        let result = scan_mod_dir(dir.path());
        assert!(matches!(result, Err(ModLoadError::NameMismatch { .. })));
    }

    #[test]
    fn test_scan_rejects_invalid_json() {
        let dir = temp_dir();
        let mod_dir = dir.path().join("broken");
        fs::create_dir_all(&mod_dir).unwrap();
        fs::write(mod_dir.join("mod.json"), "not valid json").unwrap();
        let result = scan_mod_dir(dir.path());
        assert!(matches!(result, Err(ModLoadError::ParseManifest { .. })));
    }

    #[test]
    fn test_loaded_mods_manifest_by_name() {
        let dir = temp_dir();
        write_mod(dir.path(), "mod-a", &["a.gltf"]);
        write_mod(dir.path(), "mod-b", &["b.gltf"]);
        let loaded = scan_mod_dir(dir.path()).unwrap();
        assert!(loaded.manifest_by_name("mod-a").is_some());
        assert!(loaded.manifest_by_name("mod-b").is_some());
        assert!(loaded.manifest_by_name("nonexistent").is_none());
    }

    /// Phase A.1: scan_mod_dir sorts manifests by (priority DESC, name ASC).
    /// Prevents rollback desyncs caused by OS-dependent read_dir order.
    #[test]
    fn test_scan_sorts_by_priority_desc_name_asc() {
        let dir = temp_dir();
        // Create mods in OS-arbitrary order with mixed priorities.
        // Create in reverse-alphabetical + mixed priority order to
        // ensure the sort is what's making the order, not the create order.
        write_mod_with_priority(dir.path(), "zebra-mod", &[], 50);
        write_mod_with_priority(dir.path(), "alpha-mod", &[], 100);
        write_mod_with_priority(dir.path(), "beta-mod", &[], 100);
        write_mod_with_priority(dir.path(), "gamma-mod", &[], 25);

        let loaded = scan_mod_dir(dir.path()).unwrap();
        let names: Vec<&str> = loaded.manifests.iter().map(|m| m.name.as_str()).collect();

        // Expected: priority 100 first (alpha before beta by name ASC),
        // then priority 50 (zebra), then priority 25 (gamma).
        assert_eq!(
            names,
            vec!["alpha-mod", "beta-mod", "zebra-mod", "gamma-mod"],
            "mod order should be (priority DESC, name ASC)"
        );
    }

    /// Phase A.1: mod_dirs Vec stays aligned with the sorted manifests Vec.
    /// This is critical because despawn / hot-reload use mod_dirs to
    /// identify which directory a mod came from.
    #[test]
    fn test_scan_mod_dirs_stay_aligned_with_manifests() {
        let dir = temp_dir();
        write_mod_with_priority(dir.path(), "zebra-mod", &[], 50);
        write_mod_with_priority(dir.path(), "alpha-mod", &[], 100);
        write_mod_with_priority(dir.path(), "beta-mod", &[], 100);

        let loaded = scan_mod_dir(dir.path()).unwrap();
        assert_eq!(loaded.manifests.len(), loaded.mod_dirs.len());
        for (m, d) in loaded.manifests.iter().zip(loaded.mod_dirs.iter()) {
            assert_eq!(
                d.file_name().and_then(|n| n.to_str()),
                Some(m.name.as_str()),
                "manifest {:?} should be paired with its own directory",
                m.name
            );
        }
    }
}
