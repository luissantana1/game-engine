# Rendering API (rend3 crate) — Final Target

## Public API Surface

```rust
/// Initialize the rendering backend with a window handle.
pub fn create_renderer(window: &Window, config: RenderConfig) -> Result<Renderer, RenderError>;

/// Upload a mesh to GPU memory. Returns a handle for later use.
pub fn upload_mesh(&mut self, data: &MeshData) -> MeshHandle;

/// Upload a texture to GPU memory. Returns a handle for later use.
pub fn upload_texture(&mut self, data: &[u8], format: TextureFormat) -> Result<TextureHandle, RenderError>;

/// Submit a frame for rendering. Returns when the frame is queued.
pub fn render_frame(&mut self, scene: &Scene, camera: &CameraParams) -> FrameResult;

/// Handle swapchain resize (call on WindowEvent::Resized).
pub fn resize(&mut self, window: &Window) -> Result<(), RenderError>;
```

## Key Types

```rust
pub struct RenderConfig {
    pub window_size: (u32, u32),
    pub vsync: bool,
    pub target_fps: u32,
}

pub struct Scene {
    pub renderables: Vec<Renderable>,
    pub cameras: Vec<CameraHandle>,
    pub lights: Vec<Light>,
    pub ambient_light: [f32; 3],
}

pub struct Renderable {
    pub mesh: MeshHandle,
    pub material: MaterialHandle,
    pub transform: [[f32; 4]; 4],  // row-major 4x4
}

pub struct CameraParams {
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub up: [f32; 3],
    pub fov_y_radians: f32,
    pub near_plane: f32,
    pub far_plane: f32,
}

impl CameraParams {
    pub fn view_matrix(&self) -> Matrix4<f32>;      // cgmath look_at_rh
    pub fn projection_matrix(&self, aspect: f32) -> Matrix4<f32>;  // cgmath perspective
}

pub struct Material {
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub albedo_texture: Option<TextureHandle>,
    pub normal_texture: Option<TextureHandle>,
    pub metallic_roughness_texture: Option<TextureHandle>,
}

pub struct Light {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    pub light_type: LightType,
}

pub enum LightType { Directional, Point, Spot }

pub struct FrameResult {
    pub gpu_time_us: u64,
    pub triangles_drawn: u32,
    pub draw_calls: u32,
}

// Handle types
pub type MeshHandle = u64;
pub type TextureHandle = u64;
pub type MaterialHandle = u64;
pub type CameraHandle = u64;
```

## Error Handling

- All fallible operations return `Result<T, RenderError>`
- `RenderError` variants: `InitFailed`, `OutOfMemory`, `DeviceLost`, `ShaderCompile`, `ResourceNotFound`
- Device loss triggers automatic resource re-creation

## Resource Management

```rust
pub struct ResourceManager {
    // Internal: HashMap<TypeId, HashMap<String, Arc<dyn Resource>>>
}

impl ResourceManager {
    pub fn new() -> Self;
    pub fn load<T: Resource>(&mut self, id: &str) -> ResourceHandle<T>;
    pub fn get<T: Resource>(&self, id: &str) -> Option<&T>;
    pub fn release(&mut self, id: &str);
    pub fn unload_all(&mut self);
}

pub trait Resource: Any + Send + Sync {
    fn id(&self) -> &str;
    fn load(&mut self) -> bool;
    fn unload(&mut self);
}
```
