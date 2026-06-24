# vulkanalia Reference

**URL**: <https://kylemayes.github.io/vulkanalia/>

**Repo**: <https://github.com/KyleMayes/vulkanalia>

## Overview

`vulkanalia` provides raw Vulkan bindings for Rust plus a thin idiomatic wrapper over them. It mirrors the official Vulkan tutorial (<https://vulkan-tutorial.com>) adapted for Rust. Every Vulkan function and type is linked to either the Vulkan spec or the `vulkanalia` docs.

## Project Structure

The crate is automatically generated from the Vulkan specification. Key re-exports:

```rust
use vulkanalia::prelude::v1_0::*;          // Core 1.0 types + traits
use vulkanalia::vk;                         // Raw Vulkan types
use vulkanalia::window as vk_window;        // WSI surface creation
use vulkanalia::loader::{LibloadingLoader, LIBRARY}; // Dynamic loader
```

## Common Patterns

### Builder Pattern

Most Vulkan structs use the builder pattern via `.builder()`:

```rust
let info = vk::InstanceCreateInfo::builder()
    .application_info(&app_info)
    .enabled_layer_names(&layers)
    .enabled_extension_names(&extensions);
entry.create_instance(&info, None)
```

### Extension Traits

Device/instance extensions are activated by importing extension traits:

```rust
use vulkanalia::vk::KhrSurfaceExtensionInstanceCommands;
use vulkanalia::vk::KhrSwapchainExtensionDeviceCommands;
```

### Queues

```rust
let device = instance.create_device(physical_device, &info, None)?;
let graphics_queue = device.get_device_queue(queue_family_index, 0);
```

### Loading

```rust
let loader = LibloadingLoader::new(LIBRARY)?;
let entry = Entry::new(loader)?;
```

## Tutorial Chapters (URL path)

| Chapter | Path |
|---------|------|
| Base code | `/setup/base_code.html` |
| Instance | `/setup/instance.html` |
| Validation layers | `/setup/validation_layers.html` |
| Physical devices & queue families | `/setup/physical_devices_and_queue_families.html` |
| Logical device & queues | `/setup/logical_device_and_queues.html` |
| Window surface | `/presentation/window_surface.html` |
| Swapchain | `/presentation/swapchain.html` |
| Image views | `/presentation/image_views.html` |
| Shader modules | `/pipeline/shader_modules.html` |
| Fixed functions | `/pipeline/fixed_functions.html` |
| Render passes | `/pipeline/render_passes.html` |
| Framebuffers | `/drawing/framebuffers.html` |
| Command buffers | `/drawing/command_buffers.html` |
| Rendering & presentation | `/drawing/rendering_and_presentation.html` |
| Swapchain recreation | `/swapchain/recreation.html` |
| Vertex input description | `/vertex/vertex_input_description.html` |
| Vertex buffer creation | `/vertex/vertex_buffer_creation.html` |
| Staging buffer | `/vertex/staging_buffer.html` |
| Index buffer | `/vertex/index_buffer.html` |
| Descriptor set layout & buffer | `/uniform/descriptor_set_layout_and_buffer.html` |
| Descriptor pool & sets | `/uniform/descriptor_pool_and_sets.html` |
| Images | `/texture/images.html` |
| Image view & sampler | `/texture/image_view_and_sampler.html` |
| Combined image sampler | `/texture/combined_image_sampler.html` |
| Depth buffering | `/model/depth_buffering.html` |
| Loading models | `/model/loading_models.html` |
| Generating mipmaps | `/quality/generating_mipmaps.html` |
| Multisampling | `/quality/multisampling.html` |
| Push constants | `/dynamic/push_constants.html` |
| Recycling command buffers | `/dynamic/recycling_command_buffers.html` |
| Secondary command buffers | `/dynamic/secondary_command_buffers.html` |
| Conclusion | `/conclusion.html` |

## Key Differences from C Vulkan API

- `VkResult` is returned as `Result<T, vk::ErrorCode>` (not an out-parameter)
- `allocate_descriptor_sets` returns `Vec<vk::DescriptorSet>` instead of writing to an array
- Strings use `\0`-terminated byte strings (`b"name\0"`)
- Vulkan handles are plain types (not pointers)
- Memory-mapped pointers are `*mut u8`

## Our Dependencies

```toml
vulkanalia = { version = "0.35", features = ["libloading", "window"] }
```
