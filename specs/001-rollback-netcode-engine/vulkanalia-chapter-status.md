# vulkanalia Tutorial — 38-Chapter Status

**Date**: 2026-06-24
**Source**: https://kylemayes.github.io/vulkanalia/
**Repo**: https://github.com/KyleMayes/vulkanalia/tree/master/tutorial/src
**Audit doc**: [vulkanalia-audit.md](vulkanalia-audit.md) (per-chapter narrative)
**Reference**: [vulkanalia-ref.md](vulkanalia-ref.md) (URL paths, common patterns)

## Legend

| Icon | Meaning |
|------|---------|
| ✅ | Done — matches tutorial closely |
| 🟡 | Done — adapted (deviates from tutorial pattern but functionally equivalent) |
| ❌ | Not done — needs implementation |
| 📄 | Text-only chapter (no code) |
| ✨ | Extra feature (not in tutorial) |

## Summary

| Status | Count | Chapters |
|--------|-------|----------|
| ✅ Done (matches tutorial) | 28 | 6-19, 21-29, 31-33, 35-36 |
| 🟡 Done (adapted, equivalent) | 4 | 5, 30, 34, 37 |
| ❌ Not done | 0 | — |
| 📄 Text-only | 5 | 1-4, 38 |
| ✨ Extra (not in tutorial) | — | Pipeline cache |

## Full Checklist

| # | Chapter | Section | Status | Tutorial source | Our location | Delta | Action |
|---|---------|---------|--------|----------------|--------------|-------|--------|
| 1 | Introduction | Setup | 📄 | — | — | — | — |
| 2 | Overview | Setup | 📄 | — | — | — | — |
| 3 | Development environment | Setup | 📄 | — | — | — | — |
| 4 | FAQ | Setup | 📄 | — | — | — | — |
| 5 | Base code | Setup | 🟡 | `00_base_code.rs` | `engine-core/src/main.rs` (ApplicationHandler) + `rend3/src/renderer.rs` (Renderer) | winit 0.30 API, tracing, Renderer crate split | Documented in audit Anomalies |
| 6 | Instance | Setup | ✅ | `01_instance_creation.rs` | `renderer.rs::create_instance` | — | — |
| 7 | Validation layers | Setup | ✅ | `02_validation_layers.rs` | `renderer.rs::VALIDATION_ENABLED` + debug callback | — | — |
| 8 | Physical devices & queue families | Setup | ✅ | `03_physical_device_selection.rs` | `renderer.rs::pick_physical_device`, `get_queue_family_indices` | — | — |
| 9 | Logical device & queues | Setup | ✅ | `04_logical_device.rs` | `renderer.rs::create_logical_device` | — | — |
| 10 | Window surface | Presentation | ✅ | `05_window_surface.rs` | `renderer.rs::init` (vk_window::create_surface) | — | — |
| 11 | Swapchain | Presentation | ✅ | `06_swapchain_creation.rs` | `renderer.rs::create_swapchain` | — | — |
| 12 | Image views | Presentation | ✅ | `07_image_views.rs` | `renderer.rs::create_swapchain_image_views` | — | — |
| 13 | Pipeline introduction | Pipeline | ✅ | `08_graphics_pipeline.rs` | `renderer.rs::create_pipeline` | — | — |
| 14 | Shader modules | Pipeline | ✅ | `09_shader_modules.rs` | `renderer.rs::create_shader_module` (build.rs compile) | Build-time SPIR-V compilation instead of include_bytes! | — |
| 15 | Fixed functions | Pipeline | ✅ | `10_fixed_functions.rs` | `renderer.rs::create_pipeline` (all states) | — | — |
| 16 | Render passes | Pipeline | ✅ | `11_render_passes.rs` | `renderer.rs::create_render_pass` | — | — |
| 17 | Pipeline conclusion | Pipeline | ✅ | `12_graphics_pipeline_complete.rs` | `renderer.rs::create_pipeline` (create_graphics_pipelines) | + Pipeline cache (extra) | — |
| 18 | Framebuffers | Drawing | ✅ | `13_framebuffers.rs` | `renderer.rs::create_framebuffers` | — | — |
| 19 | Command buffers | Drawing | ✅ | `14_command_buffers.rs` | `renderer.rs::create_command_pool`, `create_command_buffers` (PRIMARY) | — | — |
| 20 | Rendering & presentation | Drawing | ✅ | `15_hello_triangle.rs` | `renderer.rs::render_frame` | MAX_FRAMES_IN_FLIGHT=2, per-frame sync objects, images_in_flight | Step 1 (commit `0d88b67`) |
| 21 | Swapchain recreation | Swapchain | ✅ | `16_swapchain_recreation.rs` | `renderer.rs::recreate_swapchain`, `destroy_swapchain_objects` | — | — |
| 22 | Vertex input description | Vertex buffers | ✅ | `17_vertex_input.rs` | `mesh.rs::Vertex`, `renderer.rs::create_pipeline` (binding/attr descs) | — | — |
| 23 | Vertex buffer creation | Vertex buffers | ✅ | `18_vertex_buffer.rs` | `renderer.rs::upload_mesh_gpu` (staging buffer pattern) | — | — |
| 24 | Staging buffer | Vertex buffers | ✅ | `19_staging_buffer.rs` | `renderer.rs::create_buffer`, `copy_buffer` (shared helpers) | — | — |
| 25 | Index buffer | Vertex buffers | ✅ | `20_index_buffer.rs` | `renderer.rs::MeshGpuData`, `upload_mesh_gpu` (index_buffer) | — | — |
| 26 | Descriptor set layout & buffer | Uniform buffers | ✅ | `21_descriptor_set_layout.rs` | `renderer.rs::create_descriptor_set_layout`, `SceneUniformBufferObject`, `update_scene_ubo` | Single UBO (not per-swapchain) | Documented in audit Anomalies |
| 27 | Descriptor pool & sets | Uniform buffers | ✅ | `22_descriptor_sets.rs` | `renderer.rs::create_descriptor_pool`, `create_descriptor_set`, `write_descriptor_set` | Single descriptor set (not per-swapchain) | Documented in audit Anomalies |
| 28 | Images | Texture mapping | ✅ | `23_texture_image.rs` | `renderer.rs::create_image`, `transition_image_layout`, `begin/end_single_time_commands` | — | — |
| 29 | Image view & sampler | Texture mapping | ✅ | `24_sampler.rs` | `renderer.rs::create_image_view`, `create_texture_sampler` | — | — |
| 30 | Combined image sampler | Texture mapping | 🟡 | `25_texture_mapping.rs` | `renderer.rs::update_descriptor_set` (binding 3), push-constant colors | Vertex has no tex_coord; textures bound via update_descriptor_set | Documented in audit Anomalies |
| 31 | Depth buffering | Model | ✅ | `26_depth_buffering.rs` | `renderer.rs::create_depth_objects`, `get_depth_format` | — | — |
| 32 | Loading models | Model | ✅ | `27_model_loading.rs` | `gltf_loader.rs` (GLTF via `gltf` crate) | GLTF not OBJ; PBR materials | — |
| 33 | Generating mipmaps | Rendering quality | ✅ | `28_mipmapping.rs` | `renderer.rs::generate_mipmaps`, `create_image_with_mips`, `create_image_view_with_mips` | — | — |
| 34 | Multisampling | Rendering quality | 🟡 | `29_multisampling.rs` | `renderer.rs::MSAA_ENABLED=false` const gate; `get_max_msaa_samples`, MSAA color/depth/resolve, sample_rate_shading | Disabled on Intel (driver crash 0xC000041D). MSAA is not the root cause — gui's cmd_begin_render_pass on swapchain image crashes on Intel regardless | **Verify on non-Intel GPU** |
| 35 | Push constants | Dynamic scenes | ✅ | `30_push_constants.rs` | `renderer.rs::PushConstants` struct, `cmd_push_constants` (shadow + main) | — | — |
| 36 | Recycling command buffers | Dynamic scenes | ✅ | `31_recycling_command_buffers.rs` | `renderer.rs::render_frame` uses `reset_command_pool` per frame | Implemented as the "best" option per tutorial | — |
| 37 | Secondary command buffers | Dynamic scenes | 🟡 Disabled (Intel-incompatible, code kept) | `32_secondary_command_buffers.rs` | `renderer.rs::record_secondary_command_buffers` (kept, `#[allow(dead_code)]`) | Implementation matches the official vulkanalia tutorial source exactly (full tutorial pattern: each secondary binds pipeline + descriptor + vertex/index + push constants + draw; inheritance uses only render_pass + subpass; framebuffer omitted per spec). 5 separate test attempts on Intel Iris Xe all crashed with `0xC000041D` (driver-level). Engine currently runs the ch 36 INLINE pattern | See `troubleshooting.md` for re-enable steps; `ch37-test-plan.md` has the test procedure for non-Intel GPUs |
| 38 | Conclusion | Conclusion | 📄 | — | — | — | — |
| ✨ | Pipeline cache | Extra (not in tutorial) | ✅ | — | `renderer.rs::create_pipeline_cache`, passed to all pipelines | Step 3 (commit `02a7836`) | — |

## Cross-Reference: Integration Steps

| Step | Chapters | Feature | Status |
|------|----------|---------|--------|
| 1 | 20 | Multi-frame-in-flight (`MAX_FRAMES_IN_FLIGHT=2`) | ✅ |
| 3 | Extra | Pipeline cache | ✅ |
| 4 | 34 | MSAA multisampling | 🟡 (done, gated behind `MSAA_ENABLED=false`) |
| 5 | 37 | Secondary command buffers | 🟡 (Intel-incompatible, reverted) |
