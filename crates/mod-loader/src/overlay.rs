use crate::ModManifest;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum OverlaySource {
    BaseGame,
    Mod { name: String, directory: PathBuf },
}

#[derive(Debug, Clone)]
pub struct OverlayEntry {
    pub asset_path: String,
    pub source: OverlaySource,
    pub priority: u32,
}

#[derive(Debug, Clone)]
pub struct AssetOverlay {
    pub entries: Vec<OverlayEntry>,
}

impl Default for AssetOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl AssetOverlay {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn build(manifests: &[ModManifest], base_dir: &Path) -> Self {
        let mut entries: Vec<OverlayEntry> = manifests
            .iter()
            .flat_map(|m| {
                let mod_dir = base_dir.join(&m.name);
                m.assets.iter().map(move |asset| OverlayEntry {
                    asset_path: asset.clone(),
                    source: OverlaySource::Mod {
                        name: m.name.clone(),
                        directory: mod_dir.clone(),
                    },
                    priority: m.priority,
                })
            })
            .collect();

        entries.sort_by_key(|b| std::cmp::Reverse(b.priority));
        entries.dedup_by(|a, b| a.asset_path == b.asset_path);

        Self { entries }
    }
}
