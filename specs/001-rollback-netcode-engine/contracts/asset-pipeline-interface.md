# Asset Pipeline Interface (asset-pipe crate)

## Public API Surface

```rust
/// Initialize the asset server and register base game assets.
pub fn create_asset_server(base_path: &Path) -> AssetServer;

/// Load a mesh asset by virtual path.
pub fn load_mesh(&self, path: &str) -> Result<MeshHandle, AssetError>;

/// Load a texture asset by virtual path.
pub fn load_texture(&self, path: &str) -> Result<TextureHandle, AssetError>;

/// Load a material definition from a `.material` config file.
pub fn load_material(&self, path: &str) -> Result<MaterialHandle, AssetError>;

/// Hot-reload an asset (triggered by mod overlay change).
pub fn reload_asset(&self, path: &str) -> Result<(), AssetError>;

/// Register a mod overlay for asset resolution.
pub fn set_mod_overlay(&mut self, overlay: AssetOverlay);
```

## Key Types

```rust
pub struct AssetServer {
    registry: HashMap<String, AssetEntry>,
    gpu_cache: GpuCache,
    overlay: Option<AssetOverlay>,
}

pub enum AssetEntry {
    Mesh(MeshData),
    Texture(TextureData),
    Material(MaterialDef),
}

pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub bounds: BoundingBox,
}

pub struct TextureData {
    pub format: TextureFormat,
    pub width: u32,
    pub height: u32,
    pub mip_levels: u8,
    pub data: Vec<u8>,
}
```

## Supported Formats

| Asset Type | Source Formats | Internal Format |
|------------|---------------|-----------------|
| Mesh | .gltf, .glb | Optimized vertex/index buffers |
| Texture | .png, .jpg, .ktx2 | Compressed GPU texture |
| Material | .material (TOML/YAML) | Shader parameters + texture refs |
| Config | .json, .toml | Deserialized config values |
