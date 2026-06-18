# Rendering Interface (rend3 crate)

Last updated: 2026-06-17 — Aligned with [000-master-roadmap](../000-master-roadmap/contracts/rend3-api.md)

## Public API Surface

```rust
/// Initialize the rendering backend with a window handle.
pub fn create_renderer(window: &Window, config: RenderConfig) -> Result<Renderer, RenderError>;

/// Upload a mesh to GPU memory. Returns a handle for later use.
pub fn upload_mesh(&mut self, data: &MeshData) -> MeshHandle;

/// Submit a frame for rendering.
pub fn render_frame(&mut self, scene: &Scene, camera: &CameraParams) -> FrameResult;

/// Handle swapchain resize.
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
    pub material: u64,   // placeholder until MaterialHandle is fully wired
    pub transform: [[f32; 4]; 4],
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
    pub fn view_matrix(&self) -> Matrix4<f32>;
    pub fn projection_matrix(&self, aspect: f32) -> Matrix4<f32>;
}

pub struct Light {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
}

pub struct FrameResult {
    pub gpu_time_us: u64,
    pub triangles_drawn: u32,
    pub draw_calls: u32,
}
```

## Error Handling

- All fallible operations return `Result<T, RenderError>`
- `RenderError` is a `thiserror` enum with variants: `InitFailed`, `OutOfMemory`, `DeviceLost`, `ShaderCompile`, `ResourceNotFound`
- Device loss triggers automatic resource re-creation

## Implementation Status vs Target

| Feature | Current Status | Target |
|---------|---------------|--------|
| `render_frame(&Scene, &CameraParams)` | Takes raw `&[Matrix4]`, `&CameraParams` not wired | Use Scene + CameraParams |
| `upload_mesh()` | Not implemented (hardcoded CUBE_VERTICES) | Dynamic GPU upload from MeshData |
| `CameraParams` methods | Not implemented | `view_matrix()`, `projection_matrix()` using cgmath |
| `resize()` | Exists but never called | Called on WindowEvent::Resized |
| `Scene`/`Renderable` | Structs defined but ignored | Consumed by render_frame |
