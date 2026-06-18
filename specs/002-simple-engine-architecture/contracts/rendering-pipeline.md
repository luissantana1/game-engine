# Rendering Pipeline Contract

## Pipeline Stages

```
1. Scene Culling
   Input:  Scene (all entities with meshes)
   Output: Vec<VisibleEntity> (frustum-culled)
   
2. Render Pass Setup
   Input:  Vec<VisibleEntity>, Camera
   Output: RenderPass (color + depth attachments)
   
3. Command Generation
   Input:  RenderPass, VisibleEntities
   Output: CommandBuffer (draw calls, state changes)
   
4. Execution
   Input:  CommandBuffer
   Output: Presentable image on swapchain
   
5. Post-Processing (optional)
   Input:  Rendered image
   Output: Final presented image
```

## Render Pass Structure

```
MainPass:
  Attachment 0: Color (swapchain image)
    load_op: CLEAR, clear: [0.1, 0.1, 0.15, 1.0]
    store_op: STORE
  Attachment 1: Depth
    load_op: CLEAR, clear: 1.0
    store_op: DONT_CARE
    
  Subpass 0: Forward shading
    Color: Attachment 0
    Depth: Attachment 1
    Input: UBO + push constants per object
```

## Draw Call Ordering

```
For each frame:
  1. Update per-object uniform buffers (model, color)
  2. For each Renderable in Scene:
     a. Bind descriptor set (per-object UBO)
     b. Bind vertex + index buffer
     c. vkCmdDrawIndexed
  3. Submit command buffer to graphics queue
  4. Present swapchain image
```

## Pipeline State

```rust
pub struct PipelineConfig {
    pub topology: vk::PrimitiveTopology,       // TRIANGLE_LIST
    pub polygon_mode: vk::PolygonMode,          // FILL
    pub cull_mode: vk::CullModeFlags,           // BACK
    pub front_face: vk::FrontFace,              // CLOCKWISE (due to Y-flip)
    pub depth_test: bool,                       // true
    pub depth_write: bool,                      // true
    pub depth_compare: vk::CompareOp,            // LESS
    pub blend_enable: bool,                     // false
}
```
