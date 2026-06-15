# Rendering Interface (rend3 crate)

## Public API Surface

```rust
/// Initialize the rendering backend with a window handle.
pub fn create_renderer(window: &WindowHandle, config: RenderConfig) -> Renderer;

/// Submit a frame for rendering. Returns when the frame is queued.
pub fn render_frame(&self, scene: &Scene) -> FrameResult;

/// Load a mesh from GPU-optimized buffer data.
pub fn create_mesh(&self, data: MeshData) -> MeshHandle;

/// Load a material from shader and texture parameters.
pub fn create_material(&self, params: MaterialParams) -> MaterialHandle;

/// Create a camera for the scene.
pub fn create_camera(&self, params: CameraParams) -> CameraHandle;

/// Create a light source.
pub fn create_light(&self, params: LightParams) -> LightHandle;
```

## Key Types

```rust
pub struct RenderConfig {
    pub window_size: (u32, u32),
    pub vsync: bool,
    pub target_fps: u32,
}

pub struct Scene {
    pub cameras: Vec<CameraHandle>,
    pub renderables: Vec<Renderable>,
    pub lights: Vec<Light>,
    pub ambient_light: [f32; 3],
}

pub struct Renderable {
    pub mesh: MeshHandle,
    pub material: MaterialHandle,
    pub transform: [[f32; 4]; 4],
}

pub struct FrameResult {
    pub gpu_time_us: u64,
    pub triangles_drawn: u32,
    pub draw_calls: u32,
}
```

## Error Handling

- All fallible operations return `Result<T, RenderError>`
- `RenderError` is a `thiserror` enum with variants: `InitFailed`,
  `OutOfMemory`, `DeviceLost`, `ShaderCompile`, `ResourceNotFound`
- Device loss triggers automatic resource re-creation
