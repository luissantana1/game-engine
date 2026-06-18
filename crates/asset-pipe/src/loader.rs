use crate::error::AssetError;
use crate::{AssetServer, TextureData};
use rend3::mesh::MeshData;
use std::path::Path;

impl AssetServer {
    pub fn load_mesh(&self, path: &str) -> Result<MeshData, AssetError> {
        let resolved = self.resolve_path(path);
        if !resolved.exists() {
            return Err(AssetError::NotFound(path.to_string()));
        }
        let path_str = resolved.to_string_lossy();
        rend3::gltf_loader::load_gltf_mesh(&path_str)
            .map_err(|e| AssetError::LoadFailed(e.to_string()))
    }

    pub fn load_texture(&self, path: &str) -> Result<TextureData, AssetError> {
        let resolved = self.resolve_path(path);
        if !resolved.exists() {
            return Err(AssetError::NotFound(path.to_string()));
        }
        let img = image::open(&resolved)
            .map_err(|e| AssetError::LoadFailed(format!("Failed to load image {path}: {e}")))?;
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        Ok(TextureData {
            width,
            height,
            data: rgba.into_raw(),
        })
    }
}

pub fn load_file(path: &Path) -> Result<Vec<u8>, AssetError> {
    if !path.exists() {
        return Err(AssetError::NotFound(path.to_string_lossy().to_string()));
    }
    std::fs::read(path).map_err(|e| AssetError::LoadFailed(e.to_string()))
}
