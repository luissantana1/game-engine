use crate::filter::ModFilter;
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

    /// Build a priority-sorted asset overlay from manifests.
    /// Disabled mods (per manifest.enabled) are excluded.
    ///
    /// When `filter` is `Some`, the filter is also applied
    /// (mod names in the filter's disabled set are excluded).
    /// When `None`, only the manifest-level `enabled` flag is honored.
    pub fn build(
        manifests: &[ModManifest],
        base_dir: &Path,
        filter: Option<&ModFilter>,
    ) -> Self {
        let mut entries: Vec<OverlayEntry> = manifests
            .iter()
            .filter(|m| m.enabled)
            .filter(|m| filter.map(|f| f.is_enabled(&m.name)).unwrap_or(true))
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
