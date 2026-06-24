pub mod error;
pub mod loader;
pub mod reload;

pub use error::AssetError;

use mod_loader::overlay::AssetOverlay;
use rend3::mesh::MeshData;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct AssetServer {
    base_path: PathBuf,
    overlay: Option<AssetOverlay>,
    registry: HashMap<String, AssetEntry>,
}

#[derive(Debug, Clone)]
pub struct TextureData {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone)]
pub enum AssetEntry {
    Mesh(MeshData),
    Texture(TextureData),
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
    use std::io::Write;

    fn temp_dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn write_minimal_png(path: &Path) {
        use image::ImageEncoder;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let pixels = [255u8, 0, 0, 255];
        let mut data = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut data);
        encoder
            .write_image(&pixels, 1, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
        std::fs::write(path, &data).unwrap();
    }

    /// Write a minimal binary glTF (GLB) with a single triangle mesh.
    fn write_minimal_glb(path: &Path) {
        let json = serde_json::json!({
            "asset": { "version": "2.0", "generator": "test" },
            "scene": 0,
            "scenes": [{ "nodes": [0] }],
            "nodes": [{ "mesh": 0 }],
            "meshes": [{
                "primitives": [{
                    "attributes": { "POSITION": 0 },
                    "indices": 1
                }]
            }],
            "accessors": [
                {
                    "bufferView": 0,
                    "byteOffset": 0,
                    "componentType": 5126,
                    "count": 3,
                    "type": "VEC3",
                    "max": [1.0f32, 1.0f32, 0.0f32],
                    "min": [0.0f32, 0.0f32, 0.0f32]
                },
                {
                    "bufferView": 1,
                    "componentType": 5123,
                    "count": 3,
                    "type": "SCALAR"
                }
            ],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
                { "buffer": 0, "byteOffset": 36, "byteLength": 6 }
            ],
            "buffers": [{ "byteLength": 44 }]
        });

        let json_bytes = serde_json::to_vec(&json).unwrap();
        let json_padded_len = json_bytes.len().div_ceil(4) * 4;
        let mut json_padded = json_bytes.clone();
        json_padded.resize(json_padded_len, 0x20);

        // Binary data: 3 vertices * 3 f32s (positions) = 36 bytes, + 3 u16 indices = 6 bytes, padded to 44
        let mut bin_data = Vec::new();
        // Positions: v0=(0,0,0), v1=(1,0,0), v2=(0,1,0)
        bin_data.extend_from_slice(&0.0f32.to_le_bytes());
        bin_data.extend_from_slice(&0.0f32.to_le_bytes());
        bin_data.extend_from_slice(&0.0f32.to_le_bytes());
        bin_data.extend_from_slice(&1.0f32.to_le_bytes());
        bin_data.extend_from_slice(&0.0f32.to_le_bytes());
        bin_data.extend_from_slice(&0.0f32.to_le_bytes());
        bin_data.extend_from_slice(&0.0f32.to_le_bytes());
        bin_data.extend_from_slice(&1.0f32.to_le_bytes());
        bin_data.extend_from_slice(&0.0f32.to_le_bytes());
        // Indices: 0, 1, 2 as u16
        bin_data.extend_from_slice(&0u16.to_le_bytes());
        bin_data.extend_from_slice(&1u16.to_le_bytes());
        bin_data.extend_from_slice(&2u16.to_le_bytes());
        // Pad to 4 bytes
        while bin_data.len() % 4 != 0 {
            bin_data.push(0);
        }

        let total_len = 12 + 8 + json_padded_len + 8 + bin_data.len();

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let mut file = std::fs::File::create(path).unwrap();
        // GLB header
        file.write_all(&0x46546C67u32.to_le_bytes()).unwrap(); // magic "glTF"
        file.write_all(&2u32.to_le_bytes()).unwrap(); // version
        file.write_all(&(total_len as u32).to_le_bytes()).unwrap(); // length
        // JSON chunk
        file.write_all(&(json_padded_len as u32).to_le_bytes())
            .unwrap(); // chunk length
        file.write_all(&0x4E4F534Au32.to_le_bytes()).unwrap(); // chunk type "JSON"
        file.write_all(&json_padded).unwrap();
        // BIN chunk
        file.write_all(&(bin_data.len() as u32).to_le_bytes())
            .unwrap(); // chunk length
        file.write_all(&0x004E4942u32.to_le_bytes()).unwrap(); // chunk type "BIN\0"
        file.write_all(&bin_data).unwrap();
    }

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
        assert!(
            path_str.ends_with("base/models/cube.gltf") || path_str.ends_with("models/cube.gltf")
        );
    }

    #[test]
    fn test_load_mesh_not_found() {
        let dir = temp_dir();
        let server = AssetServer::new(dir.path());
        let result = server.load_mesh("nonexistent.glb");
        match result {
            Err(AssetError::NotFound(_)) => {} // expected
            other => panic!("expected NotFound, got {other:?}"),
        }
    }

    #[test]
    fn test_load_mesh_invalid_file() {
        let dir = temp_dir();
        let file_path = dir.path().join("bad.glb");
        std::fs::write(&file_path, b"not a valid glb file").unwrap();
        let server = AssetServer::new(dir.path());
        let result = server.load_mesh("bad.glb");
        match result {
            Err(AssetError::LoadFailed(_)) => {} // expected
            other => panic!("expected LoadFailed, got {other:?}"),
        }
    }

    #[test]
    fn test_load_mesh_valid_glb() {
        let dir = temp_dir();
        let file_path = dir.path().join("triangle.glb");
        write_minimal_glb(&file_path);
        assert!(file_path.exists(), "GLB file should exist");
        let server = AssetServer::new(dir.path());
        let result = server.load_mesh("triangle.glb");
        match result {
            Ok(mesh) => {
                assert!(!mesh.vertices.is_empty(), "should have vertices");
                assert!(!mesh.indices.is_empty(), "should have indices");
                assert_eq!(mesh.vertices.len(), 3, "triangle has 3 vertices");
                assert_eq!(mesh.indices.len(), 3, "triangle has 3 indices");
            }
            Err(e) => panic!("expected Ok, got error: {e}"),
        }
    }

    #[test]
    fn test_load_texture_not_found() {
        let dir = temp_dir();
        let server = AssetServer::new(dir.path());
        let result = server.load_texture("nonexistent.png");
        match result {
            Err(AssetError::NotFound(_)) => {} // expected
            other => panic!("expected NotFound, got {other:?}"),
        }
    }

    #[test]
    fn test_load_texture_invalid_file() {
        let dir = temp_dir();
        let file_path = dir.path().join("bad.png");
        std::fs::write(&file_path, b"not a valid image").unwrap();
        let server = AssetServer::new(dir.path());
        let result = server.load_texture("bad.png");
        match result {
            Err(AssetError::LoadFailed(_)) => {} // expected
            other => panic!("expected LoadFailed, got {other:?}"),
        }
    }

    #[test]
    fn test_load_texture_valid_png() {
        let dir = temp_dir();
        let file_path = dir.path().join("test.png");
        write_minimal_png(&file_path);
        assert!(file_path.exists(), "PNG file should exist");
        let server = AssetServer::new(dir.path());
        let result = server.load_texture("test.png");
        match result {
            Ok(texture) => {
                assert_eq!(texture.width, 1, "1 pixel wide");
                assert_eq!(texture.height, 1, "1 pixel tall");
                assert_eq!(texture.data.len(), 4, "RGBA = 4 bytes");
                assert_eq!(&texture.data, &[255, 0, 0, 255], "should be red");
            }
            Err(e) => panic!("expected Ok, got error: {e}"),
        }
    }

    #[test]
    fn test_load_file_exists() {
        let dir = temp_dir();
        let file_path = dir.path().join("data.bin");
        std::fs::write(&file_path, b"hello").unwrap();
        let result = crate::loader::load_file(&file_path);
        assert_eq!(result.unwrap(), b"hello");
    }

    #[test]
    fn test_load_file_not_found() {
        let dir = temp_dir();
        let result = crate::loader::load_file(&dir.path().join("missing.bin"));
        match result {
            Err(AssetError::NotFound(_)) => {} // expected
            other => panic!("expected NotFound, got {other:?}"),
        }
    }

    #[test]
    fn test_load_mesh_through_mod_overlay() {
        let dir = temp_dir();
        // Write GLB to base
        let base_glb = dir.path().join("models/hero.glb");
        write_minimal_glb(&base_glb);
        // Write mod that overrides
        let mod_dir = dir.path().join("mod-override");
        std::fs::create_dir_all(&mod_dir).unwrap();
        let mod_glb = mod_dir.join("models/hero.glb");
        write_minimal_glb(&mod_glb);
        let manifest = mod_loader::manifest::ModManifest {
            name: "override".to_string(),
            version: "1.0".to_string(),
            id: String::new(),
            author: None,
            description: None,
            priority: 100,
            enabled: true,
            min_engine_version: None,
            assets: vec!["models/hero.glb".to_string()],
            dependencies: vec![],
            conflicts: vec![],
            config: std::collections::HashMap::new(),
        };
        let overlay = mod_loader::overlay::AssetOverlay::build(&[manifest], dir.path(), None);
        let mut server = AssetServer::new(dir.path());
        server.set_mod_overlay(overlay);
        let result = server.load_mesh("models/hero.glb");
        assert!(result.is_ok(), "should load through mod overlay");
    }

    #[test]
    fn test_load_texture_through_mod_overlay() {
        let dir = temp_dir();
        // Write PNG to base
        let base_png = dir.path().join("textures/icon.png");
        write_minimal_png(&base_png);
        // Write mod that overrides
        let mod_dir = dir.path().join("mod-texture");
        std::fs::create_dir_all(&mod_dir).unwrap();
        let mod_png = mod_dir.join("textures/icon.png");
        write_minimal_png(&mod_png);
        let manifest = mod_loader::manifest::ModManifest {
            name: "texture-mod".to_string(),
            version: "1.0".to_string(),
            id: String::new(),
            author: None,
            description: None,
            priority: 50,
            enabled: true,
            min_engine_version: None,
            assets: vec!["textures/icon.png".to_string()],
            dependencies: vec![],
            conflicts: vec![],
            config: std::collections::HashMap::new(),
        };
        let overlay = mod_loader::overlay::AssetOverlay::build(&[manifest], dir.path(), None);
        let mut server = AssetServer::new(dir.path());
        server.set_mod_overlay(overlay);
        let result = server.load_texture("textures/icon.png");
        assert!(result.is_ok(), "should load texture through mod overlay");
    }
}
