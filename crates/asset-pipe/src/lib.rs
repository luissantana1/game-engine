pub mod error;
pub mod loader;
pub mod reload;

pub use error::AssetError;

use mod_loader::overlay::AssetOverlay;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct AssetServer {
    base_path: PathBuf,
    overlay: Option<AssetOverlay>,
    registry: HashMap<String, AssetEntry>,
}

#[derive(Debug, Clone)]
pub enum AssetEntry {
    Mesh,
    Texture,
    Material,
    Config,
}

impl AssetServer {
    pub fn new(base_path: &Path) -> Self {
        Self {
            base_path: base_path.to_path_buf(),
            overlay: None,
            registry: HashMap::new(),
        }
    }

    pub fn set_mod_overlay(&mut self, overlay: AssetOverlay) {
        self.overlay = Some(overlay);
    }

    pub fn resolve_path(&self, path: &str) -> PathBuf {
        match &self.overlay {
            Some(overlay) => mod_loader::resolver::resolve_asset(overlay, path, &self.base_path),
            None => self.base_path.join(path),
        }
    }

    pub fn register_asset(&mut self, path: String, entry: AssetEntry) {
        self.registry.insert(path, entry);
    }

    pub fn get_asset(&self, path: &str) -> Option<&AssetEntry> {
        self.registry.get(path)
    }
}

pub fn create_asset_server(base_path: &Path) -> AssetServer {
    AssetServer::new(base_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_asset_server_creation() {
        let server = AssetServer::new(Path::new("assets"));
        assert!(!server.has_overlay());
    }

    #[test]
    fn test_resolve_path_without_overlay() {
        let server = AssetServer::new(Path::new("base"));
        let path = server.resolve_path("models/cube.gltf");
        let path_str = path.to_string_lossy().replace('\\', "/");
        assert!(path_str.ends_with("base/models/cube.gltf") || path_str.ends_with("models/cube.gltf"));
    }
}
