# vulkanalia Tutorial Audit

**Date**: 2026-06-23
**Source**: https://kylemayes.github.io/vulkanalia/
**GitHub**: https://github.com/KyleMayes/vulkanalia/tree/master/tutorial/src
**Audited crate**: `crates/rend3/src/renderer.rs` (2,562 LOC, ~60 functions)

## Summary

| Status | Count | Chapters |
|--------|-------|----------|
| ✅ Done (matches tutorial closely) | 26 | 5-19, 21-32, 34†, 35 |
| ✅ Done (different approach, equivalent) | 1 | 36 |
| ⚠️ Partial (working but missing tutorial pattern) | 1 | 20 |
| ❌ Not done | 1 | 37† |
| 📄 Text-only (no code) | 5 | 1-4, 38 |
| ✨ Extra (not in tutorial) | — | Pipeline cache |

† Ch 34 (MSAA): disabled (`SampleCountFlags::_1`) — partial implementation
‡ Ch 37 (secondary cmd buffers): not implemented

## Per-Chapter Audit

### Setup: Chapters 5-9 (Base code → Logical device)

| Ch | Title | File | Our renderer | Delta | Severity |
|----|-------|------|-------------|-------|----------|
| 5 | Base code | `00_base_code.rs` | `ApplicationHandler` trait (main.rs), `Renderer` struct as `AppData`, `tracing` instead of `pretty_env_logger` | **Adapted** — winit 0.30 uses `event_loop.run_app(&mut handler)` instead of `event_loop.run(closure)`; `AppData` moved to `rend3::renderer::Renderer`; `anyhow::Result` replaced by `()` + `.expect()`; `#![allow]` block replaced by workspace `rustflags` | 🟡 Minor |
| 6 | Instance | `01_instance_creation.rs` | `create_instance` | Match (same extensions, layers, debug callback) | None |
| 7 | Validation layers | `02_validation_layers.rs` | `VALIDATION_ENABLED`, debug callback | Match | None |
| 8 | Physical devices | `03_physical_device_selection.rs` | `pick_physical_device`, `check_physical_device`, `QueueFamilyIndices` | Match (same pattern) | None |
| 9 | Logical device | `04_logical_device.rs` | `create_logical_device`, `DeviceCreateInfo` | Match | None |

### Presentation: Chapters 10-12 (Surface → Image views)

| Ch | Title | File | Our renderer | Delta | Severity |
|----|-------|------|-------------|-------|----------|
| 10 | Window surface | `05_window_surface.rs` | `vk_window::create_surface` in `init` | Match | None |
| 11 | Swapchain | `06_swapchain_creation.rs` | `create_swapchain` | Match (same formula: min_image_count+1, FIFO/MAILBOX, B8G8R8A8_SRGB) | None |
| 12 | Image views | `07_image_views.rs` | `create_swapchain_image_views` | Match | None |

### Pipeline: Chapters 13-17 (Introduction → Conclusion)

| Ch | Title | File | Our renderer | Delta | Severity |
|----|-------|------|-------------|-------|----------|
| 13 | Pipeline intro | `08_graphics_pipeline.rs` | `create_pipeline` | Match | None |
| 14 | Shader modules | `09_shader_modules.rs` | `create_shader_module` (uses `include_bytes!`) | Match | None |
| 15 | Fixed functions | `10_fixed_functions.rs` | vertex input, input assembly, viewport, rasterization, MSAA, depth/stencil, color blend | Match (all states present) | None |
| 16 | Render passes | `11_render_passes.rs` | `create_render_pass` (includes subpass + dependency) | Match | None |
| 17 | Pipeline conclusion | `12_graphics_pipeline_complete.rs` | `create_graphics_pipelines` | Match | None |

### Drawing: Chapters 18-20 (Framebuffers → Rendering)

| Ch | Title | File | Our renderer | Delta | Severity |
|----|-------|------|-------------|-------|----------|
| 18 | Framebuffers | `13_framebuffers.rs` | `create_framebuffers` (1 per swapchain image) | Match | None |
| 19 | Command buffers | `14_command_buffers.rs` | `create_command_buffers` (PRIMARY level, 1 per framebuffer) | Match | None |
| 20 | Rendering & presentation | `15_hello_triangle.rs` | Single fence/semaphore pair + single command buffer set | **Partial** — tutorial uses `MAX_FRAMES_IN_FLIGHT=2` with per-frame sync objects + `images_in_flight` per-image fences. Our renderer uses 1 fence shared across all frames. | ⚠️ **Fix in Step 1** |

### Swapchain: Chapter 21 (Recreation)

| Ch | Title | File | Our renderer | Delta | Severity |
|----|-------|------|-------------|-------|----------|
| 21 | Swapchain recreation | `16_swapchain_recreation.rs` | `recreate_swapchain` (device_wait_idle → destroy → recreate) | Match (same pattern) | None |

### Vertex buffers: Chapters 22-25

| Ch | Title | File | Our renderer | Delta | Severity |
|----|-------|------|-------------|-------|----------|
| 22 | Vertex input description | `17_vertex_input.rs` | `vertex_binding_description`, `vertex_attribute_descriptions` | Match | None |
| 23 | Vertex buffer creation | `18_vertex_buffer.rs` | `create_buffer`, `upload_mesh_gpu` (uses staging buffer) | Match (same staging pattern) | None |
| 24 | Staging buffer | `19_staging_buffer.rs` | `copy_buffer` + `begin_single_time_commands` | Match | None |
| 25 | Index buffer | `20_index_buffer.rs` | Index buffer in `MeshGpuData` | Match | None |

### Uniform buffers: Chapters 26-27

| Ch | Title | File | Our renderer | Delta | Severity |
|----|-------|------|-------------|-------|----------|
| 26 | Descriptor set layout | `21_descriptor_set_layout.rs` | `create_descriptor_set_layout` (scene UBO + texture sampler) | Match | None |
| 27 | Descriptor pool & sets | `22_descriptor_sets.rs` | `create_descriptor_pool`, `create_descriptor_set`, `write_descriptor_set` | Match | None |

### Texture mapping: Chapters 28-30

| Ch | Title | File | Our renderer | Delta | Severity |
|----|-------|------|-------------|-------|----------|
| 28 | Images | `23_texture_image.rs` | `create_image`, `create_image_with_mips`, `upload_texture` | Match (same staging → transition → copy) | None |
| 29 | Image view & sampler | `24_sampler.rs` | `create_image_view`, `create_texture_sampler` (anisotropy, mipmap mode) | Match | None |
| 30 | Combined image sampler | `25_texture_mapping.rs` | Combined in `write_descriptor_set` | Match | None |

### Model: Chapters 31-32

| Ch | Title | File | Our renderer | Delta | Severity |
|----|-------|------|-------------|-------|----------|
| 31 | Depth buffering | `26_depth_buffering.rs` | `create_depth_objects` (D32 format, DEPTH_STENCIL_ATTACHMENT) | Match | None |
| 32 | Loading models | `27_model_loading.rs` | `gltf_loader.rs` (GLTF via `gltf` crate, not `tobj`) | Different format (GLTF vs OBJ) but equivalent | None |

### Rendering quality: Chapters 33-34

| Ch | Title | File | Our renderer | Delta | Severity |
|----|-------|------|-------------|-------|----------|
| 33 | Generating mipmaps | `28_mipmapping.rs` | `generate_mipmaps` (uses `cmd_blit_image`, same pipeline barrier pattern) | Match | None |
| 34 | Multisampling | `29_multisampling.rs` | All `SampleCountFlags::_1` — **no MSAA color/depth images or resolve attachments** | ❌ **Not done (MSAA disabled)** | ⚠️ **Fix in Step 4** |

### Dynamic scenes: Chapters 35-37

| Ch | Title | File | Our renderer | Delta | Severity |
|----|-------|------|-------------|-------|----------|
| 35 | Push constants | `30_push_constants.rs` | `PushConstants` struct + `cmd_push_constants` in both shadow and main passes | Match (same range-based push constant pattern) | None |
| 36 | Recycling command buffers | `31_recycling_command_buffers.rs` | Uses `reset_command_pool` per frame (the *better* approach from the tutorial) | Our approach is equivalent or better | None |
| 37 | Secondary command buffers | `32_secondary_command_buffers.rs` | Not implemented — only PRIMARY command buffers used | ❌ **Not done** | ⚠️ **Fix in Step 5** |

### Conclusion: Chapter 38 (text only)

No code. Skip.

## Extra items (not in tutorial)

| Feature | Our status | Severity |
|---------|-----------|----------|
| Pipeline cache | `vk::PipelineCache::null()` everywhere | ⚠️ **Fix in Step 3** |
| Forward+ light culling (compute) | Implemented (`light_cull.comp`) | ✅ Already done |
| Frustum culling | Implemented (`culling.rs`) | ✅ Already done |
| ImGui overlay | Implemented (`gui.rs`, 891 LOC) | ✅ Already done |
| Shadow mapping | Implemented (shadow pipeline + framebuffer + shaders) | ✅ Already done |
| GLTF PBR materials/textures | Implemented (`gltf_loader.rs` + `upload_gltf_textures`) | ✅ Already done |
| GPU timestamps | Implemented (`create_timestamp_pool`) | ✅ Already done |
| Device-lost graceful handling | Implemented (OUT_OF_DATE_KHR + DEVICE_LOST → recreate) | ✅ Already done |

## Anomalies (deviations not covered by Steps 1-5)

| Deviation | Chapters | Why | Impact |
|-----------|----------|-----|--------|
| winit 0.30 `ApplicationHandler` replaces winit 0.29 `event_loop.run(closure)` | 5 | winit 0.30 removed `run()` in favor of `run_app()` | All base-code patterns adapted; functionally equivalent |
| `pretty_env_logger` replaced with `tracing` | 5, 7 | Per project constitution (structured logging) | No impact — logging works identically |
| `AppData` flattened into `Renderer` struct across multiple files | 5+ | Multi-crate workspace architecture (rend3 owns render state, not main.rs) | Cleaner separation; harder to map 1:1 to tutorial's single-file `AppData` but equivalent |
| Vertex has no `tex_coord`; textures bound via `update_descriptor_set` at binding 3 | 30 | PBR materials use push-constant colors; textures are optional (GLTF-loaded) | Functionally equivalent — combined image sampler still works |
| Single UBO + descriptor set (not per-swapchain) | 26, 27 | Our UBO is host-coherent + host-visible; per-swapchain disambiguation isn't needed for coherent memory | Slightly less throughput but correct; could migrate to per-swapchain if profiling shows a bottleneck |

## Key patterns to replicate from the tutorial

### Multi-frame-in-flight (ch 20, `15_hello_triangle.rs`)
```
const MAX_FRAMES_IN_FLIGHT: usize = 2;

// Per-frame sync objects (not per-swapchain):
image_available_semaphores: Vec<vk::Semaphore>  // [MAX_FRAMES_IN_FLIGHT]
render_finished_semaphores: Vec<vk::Semaphore>  // [MAX_FRAMES_IN_FLIGHT]
in_flight_fences: Vec<vk::Fence>                // [MAX_FRAMES_IN_FLIGHT]

// Per-swapchain-image fences:
images_in_flight: Vec<vk::Fence>                // [swapchain_images.len()]

// Usage:
let in_flight_fence = data.in_flight_fences[frame];
device.wait_for_fences(&[in_flight_fence], true, u64::MAX)?;
let image_index = device.acquire_next_image_khr(
    data.swapchain, u64::MAX,
    data.image_available_semaphores[frame],   // per-frame semaphore
    vk::Fence::null(),                         // fence in acquire is null!
)?;
if !data.images_in_flight[image_index].is_null() {
    device.wait_for_fences(&[data.images_in_flight[image_index]], true, u64::MAX)?;
}
data.images_in_flight[image_index] = in_flight_fence;
// ... submit with per-frame semaphores ...
frame = (frame + 1) % MAX_FRAMES_IN_FLIGHT;
```

### MSAA (ch 34, `29_multisampling.rs`)
```
data.msaa_samples = get_max_msaa_samples(instance, data);

// Color attachment: samples = msaa_samples, store_op = STORE
//   -> final_layout = COLOR_ATTACHMENT_OPTIMAL (not PRESENT_SRC_KHR)
// Resolve attachment: samples = _1, store_op = STORE
//   -> final_layout = PRESENT_SRC_KHR
// Depth attachment: samples = msaa_samples, store_op = DONT_CARE

// Subpass: color_attachments + resolve_attachments + depth_stencil_attachment

// Framebuffer: [color_image_view, depth_image_view, swapchain_image_view]
// Color image: TRANSIENT_ATTACHMENT | COLOR_ATTACHMENT, DEVICE_LOCAL

// Pipeline: sample_shading_enable(true), min_sample_shading(0.2)
```

### Secondary command buffers (ch 37, `32_secondary_command_buffers.rs`)
```
// Per-framebuffer command pools (TRANSIENT):
command_pools: Vec<vk::CommandPool>  // [swapchain_images.len()]

// In render loop:
device.reset_command_pool(command_pool, vk::CommandPoolResetFlags::empty())?;
// SubpassContents::SECONDARY_COMMAND_BUFFERS in begin_render_pass
// Per-mesh secondary buffers with CommandBufferInheritanceInfo:
let inheritance_info = vk::CommandBufferInheritanceInfo::builder()
    .render_pass(data.render_pass)
    .subpass(0)
    .framebuffer(data.framebuffers[image_index]);

let info = vk::CommandBufferBeginInfo::builder()
    .flags(vk::CommandBufferUsageFlags::RENDER_PASS_CONTINUE)
    .inheritance_info(&inheritance_info);

device.begin_command_buffer(command_buffer, &info)?;
// ... per-mesh cmds (bind pipeline, buffers, descriptors, push constants, draw) ...
device.end_command_buffer(command_buffer)?;

device.cmd_execute_commands(command_buffer, &secondary_command_buffers[..]);
```
