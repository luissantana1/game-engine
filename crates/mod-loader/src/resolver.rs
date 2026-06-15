use crate::error::ModError;
use crate::overlay::{AssetOverlay, OverlaySource};
use std::path::{Path, PathBuf};

pub fn resolve_asset(overlay: &AssetOverlay, path: &str, base_path: &Path) -> PathBuf {
    if path.contains("..") {
        return base_path.join(path);
    }

    for entry in overlay.entries.iter().rev() {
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
