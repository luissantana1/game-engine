use crate::error::AssetError;
use crate::AssetServer;
use std::path::Path;

impl AssetServer {
    pub fn load_mesh(&self, path: &str) -> Result<Vec<u8>, AssetError> {
        let resolved = self.resolve_path(path);
        if !resolved.exists() {
            return Err(AssetError::NotFound(path.to_string()));
        }
        std::fs::read(&resolved).map_err(|e| AssetError::LoadFailed(e.to_string()))
    }

    pub fn load_texture(&self, path: &str) -> Result<Vec<u8>, AssetError> {
        let resolved = self.resolve_path(path);
        if !resolved.exists() {
            return Err(AssetError::NotFound(path.to_string()));
        }
        std::fs::read(&resolved).map_err(|e| AssetError::LoadFailed(e.to_string()))
    }
}

pub fn load_file(path: &Path) -> Result<Vec<u8>, AssetError> {
    if !path.exists() {
        return Err(AssetError::NotFound(path.to_string_lossy().to_string()));
    }
    std::fs::read(path).map_err(|e| AssetError::LoadFailed(e.to_string()))
}
