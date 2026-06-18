# rend3 Roadmap: Current → Target Architecture

## Current State

```
Renderer {
    // Single hardcoded mesh data
    CUBE_VERTICES: &[Vertex],
    CUBE_INDICES: &[u16],
    
    // Single vertex/index buffer pair
    vertex_buffer, vertex_buffer_memory,
    index_buffer, index_buffer_memory,
    
    // Per-object UBOs (MAX_OBJECTS=64)
    uniform_buffers: Vec<vk::Buffer>,
    uniform_buffers_mapped: Vec<*mut u8>,
    descriptor_sets: Vec<vk::DescriptorSet>,
    
    // Scene/Renderable defined but unused
    // CameraParams defined but no matrix methods
    // No resize handling
    // No resource manager
    // No scene graph
}
```

## Target State (after all phases)

```rust
Renderer {
    // Dynamic mesh storage
    meshes: HashMap<MeshHandle, MeshGpuData>,
    next_mesh_id: u64,
    
    // Dynamic texture storage
    textures: HashMap<TextureHandle, TextureGpuData>,
    next_texture_id: u64,
    
    // Per-object UBOs (dynamic array, not fixed MAX)
    uniform_buffers: Vec<vk::Buffer>,
    uniform_buffers_mapped: Vec<*mut u8>,
    descriptor_sets: Vec<vk::DescriptorSet>,
    
    // Resource management
    resource_manager: ResourceManager,
    
    // Scene graph (optional, externally managed)
    
    // Pipeline config
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    
    // Swapchain (with resize support)
    swapchain: vk::SwapchainKHR,
    swapchain_images: Vec<vk::Image>,
    swapchain_image_views: Vec<vk::ImageView>,
    framebuffers: Vec<vk::Framebuffer>,
    swapchain_extent: vk::Extent2D,
    
    // Sync
    image_available: Vec<vk::Semaphore>,
    render_finished: Vec<vk::Semaphore>,
    in_flight_fences: Vec<vk::Fence>,
    current_frame: usize,
}
```

## Migration Steps

| Step | Change | T-NNN |
|------|--------|-------|
| 1 | Add `meshes: HashMap<MeshHandle, MeshGpuData>` to Renderer | T-101 |
| 2 | Add `pub fn upload_mesh(&mut self, data: &MeshData) -> MeshHandle` | T-101 |
| 3 | Remove CUBE_VERTICES/CUBE_INDICES constants | T-102 |
| 4 | Remove `create_vertex_buffer`/`create_index_buffer` | T-102 |
| 5 | Cache cube mesh in `renderer.init()` via `upload_mesh()` | T-101 |
| 6 | Change `render_frame` to accept `&Scene, &CameraParams` | T-103 |
| 7 | Iterate `scene.renderables`, look up mesh, bind, draw | T-103 |
| 8 | Add `CameraParams::view_matrix()` and `projection_matrix()` | T-104 |
| 9 | Add `pub fn resize(&mut self, window: &Window)` | T-105 |
| 10 | Handle `WindowEvent::Resized` in main.rs | T-105 |
| 11 | Update main.rs to build Scene + CameraParams | T-106 |
| 12 | Add resource manager module | T-111 |
| 13 | Add event system module | T-112 |
| 14 | Replace UBO with push constants for materials | T-302 |
| 15 | Add PBR lighting to fragment shader | T-301 |
| 16 | Add GLTF loading | T-107, T-306 |
| 17 | Add scene graph module | T-307 |
