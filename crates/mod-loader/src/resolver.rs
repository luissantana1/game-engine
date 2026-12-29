use crate::error::ModError;
use crate::overlay::{AssetOverlay, OverlaySource};
use std::path::{Path, PathBuf};

/// Where `path` is: in the mod with the highest priority that has it, or
/// under `base_path`.
pub fn resolve_asset(overlay: &AssetOverlay, path: &str, base_path: &Path) -> PathBuf {
    if path.contains("..") {
        return base_path.join(path);
    }

    for entry in &overlay.entries {
        if entry.asset_path == path {
            match &entry.source {
                OverlaySource::Mod { directory, .. } => {
                    let mod_path = directory.join(path);
                    if mod_path.exists() {
                        return mod_path;
                    }
                }
                OverlaySource::BaseGame => {}
            }
        }
    }

    base_path.join(path)
}

pub fn validate_path(path: &str) -> Result<(), ModError> {
    if path.contains("..") {
        return Err(ModError::PathTraversal(path.to_string()));
    }
    if path.contains("\\") {
        return Err(ModError::PathTraversal(path.to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::ModManifest;

    #[test]
    fn the_mod_with_the_highest_priority_wins() {
        let dir = std::env::temp_dir().join(format!("resolver-{}", std::process::id()));
        let manifest = |name: &str, priority: u32, asset: &str| {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            std::fs::write(dir.join(name).join(asset), "").unwrap();
            let json = format!(r#"{{"name":"{name}","priority":{priority},"assets":["{asset}"]}}"#);
            ModManifest::from_json(&json).unwrap()
        };
        // Another mod's file sits between the two in priority.
        let mods = [
            manifest("low", 1, "a.json"),
            manifest("middle", 2, "b.json"),
            manifest("high", 3, "a.json"),
        ];
        let overlay = AssetOverlay::build(&mods, &dir, None);
        let found = resolve_asset(&overlay, "a.json", Path::new("base"));
        let missing = resolve_asset(&overlay, "c.json", Path::new("base"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found, dir.join("high").join("a.json"));
        assert_eq!(missing, Path::new("base").join("c.json"));
    }
}
