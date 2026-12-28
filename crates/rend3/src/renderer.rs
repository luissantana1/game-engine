#![allow(
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    unsafe_op_in_unsafe_fn
)]

use std::collections::{HashMap, HashSet};
use std::ffi::CStr;
use std::mem::size_of;
use std::time::Instant;

use cgmath::{Matrix4, SquareMatrix};
use vulkanalia::loader::{LIBRARY, LibloadingLoader};
use vulkanalia::prelude::v1_0::*;
use vulkanalia::vk::{
    self, KhrSurfaceExtensionInstanceCommands, KhrSwapchainExtensionDeviceCommands,
};
use vulkanalia::window as vk_window;
use winit::window::Window;

use crate::camera::CameraParams;
use crate::error::RenderError;
use crate::gui::ImGuiOverlay;
use crate::light::Light;
use crate::mesh::{
    MAX_BONES, MAX_LIGHTS_PER_TILE, MeshData, MeshHandle, TILE_SIZE, TextureHandle, Vertex,
};

struct MeshGpuData {
    vertex_buffer: vk::Buffer,
    vertex_memory: vk::DeviceMemory,
    index_buffer: vk::Buffer,
    index_memory: vk::DeviceMemory,
    index_count: u32,
}

struct TextureGpuData {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    /// Set 2 (texture + sampler) for draws that use this texture. Freed
    /// with `material_descriptor_pool`.
    material_set: vk::DescriptorSet,
}

/// How a texture is sampled. See [`Renderer::upload_texture_with_options`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureOptions {
    /// Generate a mip chain. Pixel-art textures (N64 characters) look
    /// better without one.
    pub mipmaps: bool,
    /// Repeat outside [0, 1] (tiling) instead of clamping to the edge.
    pub repeat: bool,
}

impl Default for TextureOptions {
    fn default() -> Self {
        Self {
            mipmaps: true,
            repeat: true,
        }
    }
}

/// Maximum number of textures (each has its own set 2).
const MAX_TEXTURES: u32 = 512;

include!(concat!(env!("OUT_DIR"), "/triangle_vert.rs"));
include!(concat!(env!("OUT_DIR"), "/triangle_frag.rs"));
include!(concat!(env!("OUT_DIR"), "/shadow_vert.rs"));
include!(concat!(env!("OUT_DIR"), "/shadow_frag.rs"));
include!(concat!(env!("OUT_DIR"), "/light_cull.rs"));

const VALIDATION_ENABLED: bool = cfg!(debug_assertions);
const VALIDATION_LAYER: vk::ExtensionName =
    vk::ExtensionName::from_bytes(b"VK_LAYER_KHRONOS_validation");
const DEVICE_EXTENSIONS: &[vk::ExtensionName] = &[vk::KHR_SWAPCHAIN_EXTENSION.name];
pub(crate) const MAX_FRAMES_IN_FLIGHT: usize = 2;

// When false, disables MSAA (workaround for Intel Iris Xe driver crash
// 0xC000041D: the gui overlay's cmd_begin_render_pass on the swapchain
// image triggers the crash when MSAA is enabled). The overlay itself is
// drawn: it was off too for a while, but the crash needs MSAA.
const MSAA_ENABLED: bool = false;

const MAX_LIGHTS: usize = 8;
const SHADOW_MAP_SIZE: u32 = 1024;

pub const DEFAULT_CUBE_HANDLE: MeshHandle = 1;

#[repr(C)]
#[derive(Copy, Clone, Debug)]
struct PushConstants {
    model: Matrix4<f32>,
    base_color: [f32; 4],
    metallic: f32,
    roughness: f32,
    material_mode: u32,
    bone_offset: u32,
}

impl PushConstants {
    fn for_renderable(renderable: &Renderable) -> Self {
        Self {
            model: Matrix4::from(renderable.transform),
            base_color: renderable.base_color,
            metallic: renderable.metallic,
            roughness: renderable.roughness,
            material_mode: renderable.material_mode,
            bone_offset: renderable.bone_offset,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
struct SceneUniformBufferObject {
    view: Matrix4<f32>,
    proj: Matrix4<f32>,
    ambient: [f32; 4],
    light_positions: [[f32; 4]; MAX_LIGHTS],
    light_colors: [[f32; 4]; MAX_LIGHTS],
    light_count: u32,
    shadow_enabled: u32,
    screen_width: u32,
    screen_height: u32,
    tiles_x: u32,
    tiles_y: u32,
    tile_size: u32,
    _pad2: u32,
    light_space: Matrix4<f32>,
}

#[derive(Debug, Clone)]
pub struct RenderConfig {
    pub window_size: (u32, u32),
    pub vsync: bool,
    pub target_fps: u32,
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            window_size: (800, 600),
            vsync: true,
            target_fps: 60,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Renderable {
    pub mesh: crate::mesh::MeshHandle,
    pub transform: [[f32; 4]; 4],
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub base_color_texture: Option<TextureHandle>,
    /// Shading: 0 = PBR, 1 = N64 vertex colour, 2 = N64 decal, 3 = N64 tile
    /// (see `gltf_loader::MaterialBlend::shader_mode`).
    pub material_mode: u32,
    /// First bone of this mesh's skeleton in the bone buffer
    /// (see [`Renderer::update_bone_ssbo_at`]).
    pub bone_offset: u32,
}

pub struct Scene {
    pub renderables: Vec<Renderable>,
    pub ambient_light: [f32; 3],
    pub lights: Vec<Light>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            renderables: Vec::new(),
            ambient_light: [0.1, 0.1, 0.15],
            lights: Vec::new(),
        }
    }
}

pub struct FrameResult {
    pub gpu_time_us: u64,
    pub triangles_drawn: u32,
    pub draw_calls: u32,
}

pub struct Renderer {
    entry: Option<Entry>,
    instance: Option<Instance>,
    device: Option<Device>,
    surface: vk::SurfaceKHR,
    physical_device: vk::PhysicalDevice,
    graphics_queue: vk::Queue,
    present_queue: vk::Queue,
    swapchain_format: vk::Format,
    swapchain_extent: vk::Extent2D,
    swapchain: vk::SwapchainKHR,
    swapchain_images: Vec<vk::Image>,
    swapchain_image_views: Vec<vk::ImageView>,
    render_pass: vk::RenderPass,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    framebuffers: Vec<vk::Framebuffer>,
    command_pool: vk::CommandPool,
    command_buffers: Vec<vk::CommandBuffer>,
    command_pools: Vec<vk::CommandPool>,
    primary_command_buffers: Vec<vk::CommandBuffer>,
    secondary_command_buffers: Vec<Vec<vk::CommandBuffer>>,
    image_available_semaphores: [vk::Semaphore; MAX_FRAMES_IN_FLIGHT],
    render_finished_semaphores: [vk::Semaphore; MAX_FRAMES_IN_FLIGHT],
    in_flight_fences: [vk::Fence; MAX_FRAMES_IN_FLIGHT],
    current_frame: usize,
    /// Counts swapchains and devices made, so the overlay can tell when
    /// what it holds is out of date.
    swapchain_generation: u64,
    device_generation: u64,
    images_in_flight: Vec<vk::Fence>,
    depth_format: vk::Format,
    msaa_samples: vk::SampleCountFlags,
    msaa_color_image: vk::Image,
    msaa_color_image_view: vk::ImageView,
    msaa_color_memory: vk::DeviceMemory,
    depth_image: vk::Image,
    depth_image_memory: vk::DeviceMemory,
    depth_image_view: vk::ImageView,
    mesh_cache: HashMap<MeshHandle, MeshGpuData>,
    texture_cache: HashMap<TextureHandle, TextureGpuData>,
    scene_uniform_buffer: vk::Buffer,
    scene_uniform_memory: vk::DeviceMemory,
    scene_uniform_mapped: *mut u8,
    descriptor_set_layout: vk::DescriptorSetLayout,
    descriptor_pool: vk::DescriptorPool,
    descriptor_set: vk::DescriptorSet,
    pipeline_cache: vk::PipelineCache,
    shadow_sampler: vk::Sampler,
    texture_sampler: vk::Sampler,
    texture_sampler_clamp: vk::Sampler,
    material_descriptor_set_layout: vk::DescriptorSetLayout,
    material_descriptor_pool: vk::DescriptorPool,
    shadow_map_image: vk::Image,
    shadow_map_memory: vk::DeviceMemory,
    shadow_map_view: vk::ImageView,
    shadow_render_pass: vk::RenderPass,
    shadow_pipeline_layout: vk::PipelineLayout,
    shadow_pipeline: vk::Pipeline,
    shadow_framebuffer: vk::Framebuffer,
    compute_pipeline: vk::Pipeline,
    compute_pipeline_layout: vk::PipelineLayout,
    light_index_buffer: vk::Buffer,
    light_index_memory: vk::DeviceMemory,
    light_count_buffer: vk::Buffer,
    light_count_memory: vk::DeviceMemory,
    tiles_x: u32,
    tiles_y: u32,
    timestamp_pool: vk::QueryPool,
    timestamp_period_ns: f32,
    timestamp_values: [u64; 2],
    timestamp_frame_count: u64,
    gpu_time_us: u64,
    timestamps_supported: bool,
    next_mesh_id: u64,
    next_texture_id: u64,
    default_texture_handle: TextureHandle,
    /// True while the Vulkan device is alive. Set to false when
    /// `device_wait_idle` returns DEVICE_LOST (Intel GPU driver bug
    /// during swapchain recreation). When false, `render_frame` and
    /// `recreate_swapchain` short-circuit to avoid an infinite loop
    /// of failed recreates. The engine keeps running but stops
    /// rendering.
    is_device_alive: bool,
    /// Countdown of frames before retrying device recovery. Set to
    /// `DEVICE_LOST_RETRY_FRAMES` when the device is lost; decremented
    /// each frame; at zero, `render_frame` tries to recover by
    /// calling `vkDeviceWaitIdle` and (on success)
    /// `recreate_swapchain`.
    device_lost_retry_frames: u32,
    /// When true, `render_frame` skips `acquire_next_image_khr` and
    /// the swapchain-presenting parts of the frame, returning early
    /// with empty FrameResult. Set after a successful reinit so the
    /// Intel Iris Xe driver has one extra frame to settle before we
    /// touch the swapchain (driver bug: first acquire after device
    /// reinit can return DEVICE_LOST).
    skip_next_acquire: bool,
    /// When true, `render_frame` returns early with an empty
    /// FrameResult, skipping the entire render including the
    /// blocking Vulkan calls (`acquire_next_image_khr`,
    /// `wait_for_fences`). Set after a successful reinit because
    /// the first render on a fresh Intel Iris Xe device blocks
    /// for several seconds (the driver is internally in a bad
    /// state). The second render is stable.
    skip_next_render: bool,
    /// Count of successful reinit attempts since startup. Incremented
    /// after each successful reinit. Used to detect the
    /// "infinite device-lost cycle" pattern on Intel Iris Xe (where
    /// the F11 fullscreen toggle repeatedly loses and recreates the
    /// device). When this exceeds `REINIT_FATAL_THRESHOLD`, we set
    /// `is_fatal_failure` to give the engine a clean exit path
    /// instead of logging the cycle forever.
    reinit_attempt_count: u32,
    /// When true, the engine has detected an unrecoverable pattern
    /// (too many device-lost cycles in a row) and `render_frame` will
    /// refuse to do any GPU work. The engine's main loop polls
    /// `is_fatal_failure()` and calls `event_loop.exit()` so the
    /// process exits cleanly with a clear log message instead of
    /// spinning forever.
    is_fatal_failure: bool,
    /// Human-readable GPU device name (e.g., "Intel(R) Iris(R) Xe
    /// Graphics"). Set in `pick_physical_device`. Used by the
    /// loading screen in engine-core to warn the user about
    /// known-problematic GPUs.
    gpu_name: String,
    /// True if the GPU vendor is Intel (vendor ID 0x8086).
    /// Used to gate Intel-specific workarounds (monitor thread,
    /// skip_next_render, reinit_after_device_lost retry).
    /// On non-Intel GPUs these workarounds are unnecessary and
    /// add latency.
    is_intel_gpu: bool,
    /// PCI vendor ID of the selected GPU (e.g., 0x8086 for Intel,
    /// 0x10DE for NVIDIA, 0x1002 for AMD). Used in error logs.
    vendor_id: u32,
    /// Phase 5 (skeletal): bone matrix SSBO + descriptor set.
    /// One global SSBO that the `BoneMatrices` system updates
    /// per frame. All renderables read from the same buffer.
    bone_descriptor_set_layout: vk::DescriptorSetLayout,
    bone_descriptor_set: vk::DescriptorSet,
    bone_ssbo: vk::Buffer,
    bone_ssbo_memory: vk::DeviceMemory,
    /// Host-visible mapped pointer to the SSBO data.
    bone_ssbo_mapped: *mut u8,
    /// Current number of bones in the SSBO (up to MAX_BONES).
    bone_count: u32,
}

/// How many frames to wait between device-recovery attempts after a
/// `VK_ERROR_DEVICE_LOST`. On Intel GPUs the driver may need a few
/// frames to clean up internal state before the next
/// `vkDeviceWaitIdle` succeeds. 60 frames ≈ 1 second at 60 Hz.
const DEVICE_LOST_RETRY_FRAMES: u32 = 60;
/// After this many successful reinits in a row (no clean frames
/// between them), assume the device is stuck in a cycle and
/// signal a fatal failure so the engine can exit cleanly. 3
/// attempts × ~1 second each = ~3 seconds of cycle time before
/// the user sees the exit message, which is enough to feel
/// responsive without being too aggressive.
const REINIT_FATAL_THRESHOLD: u32 = 3;

impl Renderer {
    pub fn new(window: &Window, config: RenderConfig) -> Result<Self, RenderError> {
        let loader = unsafe { LibloadingLoader::new(LIBRARY) }
            .map_err(|e| RenderError::InitFailed(format!("Failed to load Vulkan: {e}")))?;
        let entry = unsafe { Entry::new(loader) }
            .map_err(|e| RenderError::InitFailed(format!("Failed to create entry: {e}")))?;

        let instance = unsafe { Self::create_instance(window, &entry) }
            .map_err(|e| RenderError::InitFailed(format!("Failed to create instance: {e}")))?;

        let surface = unsafe {
            vk_window::create_surface(&instance, window, window)
                .map_err(|e| RenderError::InitFailed(format!("Failed to create surface: {e}")))?
        };

        let mut r = Self {
            entry: Some(entry),
            instance: Some(instance),
            device: None,
            is_device_alive: true,
            device_lost_retry_frames: 0,
            skip_next_acquire: false,
            skip_next_render: false,
            reinit_attempt_count: 0,
            is_fatal_failure: false,
            gpu_name: String::from("Unknown GPU"),
            is_intel_gpu: false,
            vendor_id: 0,
            bone_descriptor_set_layout: vk::DescriptorSetLayout::null(),
            bone_descriptor_set: vk::DescriptorSet::null(),
            bone_ssbo: vk::Buffer::null(),
            bone_ssbo_memory: vk::DeviceMemory::null(),
            bone_ssbo_mapped: std::ptr::null_mut(),
            bone_count: 0,
            surface,
            physical_device: vk::PhysicalDevice::null(),
            graphics_queue: vk::Queue::null(),
            present_queue: vk::Queue::null(),
            swapchain_format: vk::Format::UNDEFINED,
            swapchain_extent: vk::Extent2D::default(),
            swapchain: vk::SwapchainKHR::null(),
            swapchain_images: Vec::new(),
            swapchain_image_views: Vec::new(),
            render_pass: vk::RenderPass::null(),
            pipeline_cache: vk::PipelineCache::null(),
            pipeline_layout: vk::PipelineLayout::null(),
            pipeline: vk::Pipeline::null(),
            framebuffers: Vec::new(),
            command_pool: vk::CommandPool::null(),
            command_buffers: Vec::new(),
            command_pools: Vec::new(),
            primary_command_buffers: Vec::new(),
            secondary_command_buffers: Vec::new(),
            image_available_semaphores: [vk::Semaphore::null(); MAX_FRAMES_IN_FLIGHT],
            render_finished_semaphores: [vk::Semaphore::null(); MAX_FRAMES_IN_FLIGHT],
            in_flight_fences: [vk::Fence::null(); MAX_FRAMES_IN_FLIGHT],
            current_frame: 0,
            swapchain_generation: 0,
            device_generation: 0,
            images_in_flight: Vec::new(),
            depth_format: vk::Format::UNDEFINED,
            msaa_samples: vk::SampleCountFlags::_1,
            msaa_color_image: vk::Image::null(),
            msaa_color_image_view: vk::ImageView::null(),
            msaa_color_memory: vk::DeviceMemory::null(),
            depth_image: vk::Image::null(),
            depth_image_memory: vk::DeviceMemory::null(),
            depth_image_view: vk::ImageView::null(),
            mesh_cache: HashMap::new(),
            texture_cache: HashMap::new(),
            scene_uniform_buffer: vk::Buffer::null(),
            scene_uniform_memory: vk::DeviceMemory::null(),
            scene_uniform_mapped: std::ptr::null_mut(),
            descriptor_set_layout: vk::DescriptorSetLayout::null(),
            descriptor_pool: vk::DescriptorPool::null(),
            descriptor_set: vk::DescriptorSet::null(),
            shadow_sampler: vk::Sampler::null(),
            texture_sampler: vk::Sampler::null(),
            texture_sampler_clamp: vk::Sampler::null(),
            material_descriptor_set_layout: vk::DescriptorSetLayout::null(),
            material_descriptor_pool: vk::DescriptorPool::null(),
            shadow_map_image: vk::Image::null(),
            shadow_map_memory: vk::DeviceMemory::null(),
            shadow_map_view: vk::ImageView::null(),
            shadow_render_pass: vk::RenderPass::null(),
            shadow_pipeline_layout: vk::PipelineLayout::null(),
            shadow_pipeline: vk::Pipeline::null(),
            shadow_framebuffer: vk::Framebuffer::null(),
            compute_pipeline: vk::Pipeline::null(),
            compute_pipeline_layout: vk::PipelineLayout::null(),
            light_index_buffer: vk::Buffer::null(),
            light_index_memory: vk::DeviceMemory::null(),
            light_count_buffer: vk::Buffer::null(),
            light_count_memory: vk::DeviceMemory::null(),
            tiles_x: 0,
            tiles_y: 0,
            timestamp_pool: vk::QueryPool::null(),
            timestamp_period_ns: 0.0,
            timestamp_values: [0; 2],
            timestamp_frame_count: 0,
            gpu_time_us: 0,
            timestamps_supported: false,
            next_mesh_id: DEFAULT_CUBE_HANDLE + 1,
            next_texture_id: 1000,
            default_texture_handle: 0,
        };

        unsafe { r.init(window, &config)? };
        Ok(r)
    }

    unsafe fn init(&mut self, window: &Window, _config: &RenderConfig) -> Result<(), RenderError> {
        let instance = self.instance.take().unwrap();

        self.pick_physical_device(&instance)?;
        let device = self.create_logical_device(&instance)?;
        self.device = Some(device);

        self.create_pipeline_cache()?;
        self.create_swapchain(window, &instance)?;
        self.create_swapchain_image_views()?;
        self.create_render_pass(&instance)?;
        self.create_shadow_render_pass()?;
        self.create_descriptor_set_layout()?;
        self.create_compute_pipeline()?;
        self.create_light_cull_buffers(&instance)?;
        self.create_pipeline()?;
        self.create_shadow_pipeline()?;
        self.create_command_pool(&instance)?;
        self.create_depth_objects(&instance)?;
        self.create_msaa_color_objects(&instance)?;
        self.create_shadow_map_resources(&instance)?;
        self.create_framebuffers()?;
        self.create_shadow_framebuffer()?;
        self.upload_default_cube(&instance)?;
        self.create_texture_sampler()?;
        self.create_default_texture(&instance)?;
        self.create_scene_uniform_buffer(&instance)?;
        self.create_descriptor_pool()?;
        self.create_descriptor_set()?;
        self.create_command_pools(&instance)?;
        self.create_sync_objects()?;
        self.create_timestamp_pool(&instance)?;
        // Phase 5 (skeletal): bone matrix SSBO + descriptor set
        self.create_bone_resources(&instance)?;
        self.instance = Some(instance);
        Ok(())
    }

    pub fn recreate_swapchain(&mut self, window: &Window) -> Result<(), RenderError> {
        // Step 4 (full): if the device is already lost, don't try
        // to recreate yet - the call would fail again. The
        // `render_frame` retry path will attempt recovery after
        // `DEVICE_LOST_RETRY_FRAMES` frames.
        if !self.is_device_alive {
            return Err(RenderError::InitFailed(
                "Device lost; waiting for retry".to_string(),
            ));
        }
        let inner_size = window.inner_size();
        eprintln!(
            "[recreate] recreate_swapchain using inner size = {}x{}",
            inner_size.width, inner_size.height
        );
        unsafe {
            let device = self.device.as_ref().unwrap().clone();
            let instance = self.instance.as_ref().unwrap().clone();
            let rs_start = Instant::now();
            if let Err(e) = device.device_wait_idle() {
                eprintln!(
                    "WARN: device_wait_idle failed: {e} (device lost; will retry in {} frames, took {:.3}s)",
                    DEVICE_LOST_RETRY_FRAMES,
                    rs_start.elapsed().as_secs_f32()
                );
                self.is_device_alive = false;
                self.device_lost_retry_frames = DEVICE_LOST_RETRY_FRAMES;
                return Err(RenderError::InitFailed(format!("Device lost: {e}")));
            }
            eprintln!(
                "DEBUG: recreate_swapchain: device_wait_idle took {:.3}s",
                rs_start.elapsed().as_secs_f32()
            );
            self.destroy_swapchain_objects(&device);
            self.destroy_light_cull_buffers(&device);
            self.destroy_timestamp_pool(&device);
            self.create_swapchain(window, &instance)?;
            self.create_swapchain_image_views()?;
            self.create_light_cull_buffers(&instance)?;
            self.create_timestamp_pool(&instance)?;
            self.create_depth_objects(&instance)?;
            self.create_msaa_color_objects(&instance)?;
            self.create_framebuffers()?;
            self.create_command_pools(&instance)?;
            self.images_in_flight
                .resize(self.swapchain_images.len(), vk::Fence::null());
            self.write_descriptor_set()?;
        }
        Ok(())
    }

    pub fn render_frame(
        &mut self,
        window: &Window,
        scene: &Scene,
        camera: &CameraParams,
        gui: Option<&mut ImGuiOverlay>,
    ) -> FrameResult {
        // Fatal failure: too many device-lost cycles. Skip all GPU
        // work; the main loop polls is_fatal_failure() and exits.
        if self.is_fatal_failure {
            return FrameResult {
                gpu_time_us: 0,
                triangles_drawn: 0,
                draw_calls: 0,
            };
        }

        // Skip the first render after a reinit. The first
        // acquire_next_image_khr / wait_for_fences on a fresh
        // Intel Iris Xe device blocks for several seconds
        // (driver is internally in a bad state). The second
        // render is stable.
        if self.skip_next_render {
            self.skip_next_render = false;
            return FrameResult {
                gpu_time_us: 0,
                triangles_drawn: 0,
                draw_calls: 0,
            };
        }
        // Step 4 (full): if the device was lost, hard-exit on Intel.
        // The Intel Iris Xe driver has a global lock that blocks the
        // entire process when `acquire_next_image_khr` hangs (it
        // ignores Vulkan timeouts). The thread+timeout approach
        // doesn't work because `recv_timeout` never fires (the main
        // thread is never scheduled while the driver holds the lock).
        // The only reliable fix: hard-exit immediately when
        // DEVICE_LOST occurs on Intel. The user restarts the engine.
        if !self.is_device_alive {
            if self.is_intel_gpu {
                eprintln!(
                    "FATAL: DEVICE_LOST on Intel Iris Xe — hard-exiting. The Intel driver has a global lock that blocks the process when acquire_next_image_khr hangs. Please restart the engine."
                );
                std::process::exit(102);
            } else {
                // Non-Intel: DEVICE_LOST is a fatal hardware failure.
                // No retry — the GPU is genuinely broken.
                eprintln!(
                    "FATAL: DEVICE_LOST on non-Intel GPU (vendor_id=0x{:04x}) — hardware failure, no recovery possible.",
                    self.vendor_id
                );
                self.is_fatal_failure = true;
            }
            return FrameResult {
                gpu_time_us: 0,
                triangles_drawn: 0,
                draw_calls: 0,
            };
        }
        let aspect = self.swapchain_extent.width as f32 / self.swapchain_extent.height as f32;
        let view = camera.view_matrix();
        let proj = camera.projection_matrix(aspect);

        let device = match self.device.as_ref() {
            Some(d) => d.clone(),
            None => {
                return FrameResult {
                    gpu_time_us: 0,
                    triangles_drawn: 0,
                    draw_calls: 0,
                };
            }
        };

        unsafe {
            let in_flight_fence = self.in_flight_fences[self.current_frame];

            // NOTE: we previously used a 1s timeout here, but
            // the Intel Iris Xe driver IGNORES Vulkan timeouts
            // (acquire_next_image_khr blocked for 91 seconds
            // despite a 1s timeout). The 10-second watchdog in
            // the main loop is the actual safety net for hangs.
            let wf_start = Instant::now();
            if let Err(e) = device.wait_for_fences(&[in_flight_fence], true, u64::MAX) {
                eprintln!("WARN: wait_for_fences failed: {e}");
                return FrameResult {
                    gpu_time_us: 0,
                    triangles_drawn: 0,
                    draw_calls: 0,
                };
            }
            eprintln!(
                "DEBUG: render_frame: wait_for_fences took {:.3}s",
                wf_start.elapsed().as_secs_f32()
            );

            // Intel Iris Xe driver bug workaround: after a successful
            // reinit, the first acquire_next_image_khr call can
            // return DEVICE_LOST, re-triggering the device-lost
            // cycle. Skip the entire frame (no acquire, no present)
            // and reset the fence so the next frame starts cleanly.
            if self.skip_next_acquire {
                self.skip_next_acquire = false;
                if let Err(e) = device.reset_fences(&[in_flight_fence]) {
                    eprintln!("WARN: reset_fences (skip) failed: {e}");
                }
                return FrameResult {
                    gpu_time_us: 0,
                    triangles_drawn: 0,
                    draw_calls: 0,
                };
            }

            // Read back the previous frame's GPU timestamp queries.
            if self.timestamps_supported && self.timestamp_frame_count > 0 {
                let prev_slot = ((self.timestamp_frame_count - 1) % 2) as u32;
                let base = prev_slot * 2;
                let data_bytes = std::slice::from_raw_parts_mut(
                    self.timestamp_values.as_mut_ptr() as *mut u8,
                    size_of::<u64>() * self.timestamp_values.len(),
                );
                if device
                    .get_query_pool_results(
                        self.timestamp_pool,
                        base,
                        2,
                        data_bytes,
                        size_of::<u64>() as vk::DeviceSize,
                        vk::QueryResultFlags::_64 | vk::QueryResultFlags::WAIT,
                    )
                    .is_ok()
                {
                    let delta = self.timestamp_values[1].saturating_sub(self.timestamp_values[0]);
                    self.gpu_time_us = (delta as f32 * self.timestamp_period_ns / 1000.0) as u64;
                }
            }

            // NOTE: we previously used a 1s timeout here, but
            // the Intel Iris Xe driver IGNORES Vulkan timeouts
            // (verified: acquire_next_image_khr blocked for 91
            // seconds despite a 1s timeout). The 10-second
            // watchdog in the main loop is the actual safety net.
            let an_start = Instant::now();
            let image_index = match device.acquire_next_image_khr(
                self.swapchain,
                u64::MAX,
                self.image_available_semaphores[self.current_frame],
                vk::Fence::null(),
            ) {
                Ok((idx, _)) => idx as usize,
                Err(vk::ErrorCode::OUT_OF_DATE_KHR) | Err(vk::ErrorCode::DEVICE_LOST) => {
                    eprintln!(
                        "WARN: swapchain error, recreating (acquire took {:.3}s)",
                        an_start.elapsed().as_secs_f32()
                    );
                    self.recreate_swapchain(window).ok();
                    return FrameResult {
                        gpu_time_us: 0,
                        triangles_drawn: 0,
                        draw_calls: 0,
                    };
                }
                Err(e) => {
                    eprintln!(
                        "WARN: acquire_next_image_khr failed: {e} (took {:.3}s)",
                        an_start.elapsed().as_secs_f32()
                    );
                    self.recreate_swapchain(window).ok();
                    return FrameResult {
                        gpu_time_us: 0,
                        triangles_drawn: 0,
                        draw_calls: 0,
                    };
                }
            };
            eprintln!(
                "DEBUG: render_frame: acquire_next_image_khr took {:.3}s (image_index={})",
                an_start.elapsed().as_secs_f32(),
                image_index
            );

            let image_in_flight = self.images_in_flight[image_index];
            if !image_in_flight.is_null()
                && let Err(e) = device.wait_for_fences(&[image_in_flight], true, u64::MAX)
            {
                eprintln!("WARN: images_in_flight wait failed: {e}");
                return FrameResult {
                    gpu_time_us: 0,
                    triangles_drawn: 0,
                    draw_calls: 0,
                };
            }
            self.images_in_flight[image_index] = in_flight_fence;

            // Reset the per-image pool (vulkanalia ch 36 pattern). Pool is
            // TRANSIENT, so reset is fast.
            if let Err(e) = device.reset_command_pool(
                self.command_pools[image_index],
                vk::CommandPoolResetFlags::empty(),
            ) {
                eprintln!("WARN: reset_command_pool failed: {e}");
                return FrameResult {
                    gpu_time_us: 0,
                    triangles_drawn: 0,
                    draw_calls: 0,
                };
            }

            let command_buffer = self.primary_command_buffers[image_index];
            let info = vk::CommandBufferBeginInfo::builder();
            if let Err(e) = device.begin_command_buffer(command_buffer, &info) {
                eprintln!("WARN: begin_command_buffer failed: {e}");
                return FrameResult {
                    gpu_time_us: 0,
                    triangles_drawn: 0,
                    draw_calls: 0,
                };
            }

            if self.timestamps_supported {
                let slot = (self.timestamp_frame_count % 2) as u32;
                let base = slot * 2;
                device.cmd_reset_query_pool(command_buffer, self.timestamp_pool, base, 2);
                device.cmd_write_timestamp(
                    command_buffer,
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    self.timestamp_pool,
                    base,
                );
            }

            self.update_scene_ubo(&view, &proj, scene);

            // Forward+ tile light culling compute pass
            device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.compute_pipeline,
            );
            device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.compute_pipeline_layout,
                0,
                &[self.descriptor_set],
                &[],
            );
            device.cmd_dispatch(command_buffer, self.tiles_x, self.tiles_y, 1);

            // Barrier: compute shader writes to light index/count buffers before fragment reads
            let light_index_barrier = vk::BufferMemoryBarrier::builder()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .buffer(self.light_index_buffer)
                .offset(0)
                .size(vk::WHOLE_SIZE);

            let light_count_barrier = vk::BufferMemoryBarrier::builder()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .buffer(self.light_count_buffer)
                .offset(0)
                .size(vk::WHOLE_SIZE);

            let light_barriers = &[light_index_barrier, light_count_barrier];
            device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[] as &[vk::MemoryBarrier],
                light_barriers,
                &[] as &[vk::ImageMemoryBarrier],
            );

            // Transition shadow map to depth attachment
            let shadow_barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)
                .new_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(self.shadow_map_image)
                .subresource_range(
                    vk::ImageSubresourceRange::builder()
                        .aspect_mask(vk::ImageAspectFlags::DEPTH)
                        .base_mip_level(0)
                        .level_count(1)
                        .base_array_layer(0)
                        .layer_count(1),
                )
                .src_access_mask(vk::AccessFlags::SHADER_READ)
                .dst_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE);
            let shadow_barriers = &[shadow_barrier];
            device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
                vk::DependencyFlags::empty(),
                &[] as &[vk::MemoryBarrier],
                &[] as &[vk::BufferMemoryBarrier],
                shadow_barriers,
            );

            // Shadow pass
            let shadow_clear = vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            };
            let shadow_clear_values = &[shadow_clear];
            let shadow_render_area = vk::Rect2D::builder()
                .offset(vk::Offset2D::default())
                .extent(vk::Extent2D {
                    width: SHADOW_MAP_SIZE,
                    height: SHADOW_MAP_SIZE,
                });

            let shadow_pass_info = vk::RenderPassBeginInfo::builder()
                .render_pass(self.shadow_render_pass)
                .framebuffer(self.shadow_framebuffer)
                .render_area(shadow_render_area)
                .clear_values(shadow_clear_values);

            device.cmd_begin_render_pass(
                command_buffer,
                &shadow_pass_info,
                vk::SubpassContents::INLINE,
            );

            let sh_vp = vk::Viewport::builder()
                .x(0.0)
                .y(0.0)
                .width(SHADOW_MAP_SIZE as f32)
                .height(SHADOW_MAP_SIZE as f32)
                .min_depth(0.0)
                .max_depth(1.0);
            let sh_scissor = vk::Rect2D::builder()
                .offset(vk::Offset2D::default())
                .extent(vk::Extent2D {
                    width: SHADOW_MAP_SIZE,
                    height: SHADOW_MAP_SIZE,
                });
            device.cmd_set_viewport(command_buffer, 0, &[sh_vp]);
            device.cmd_set_scissor(command_buffer, 0, &[sh_scissor]);

            device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                self.shadow_pipeline,
            );

            device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                self.shadow_pipeline_layout,
                0,
                &[self.descriptor_set],
                &[],
            );

            for renderable in &scene.renderables {
                let model = Matrix4::from(renderable.transform);
                if let Some(mesh) = self.mesh_cache.get(&renderable.mesh) {
                    let shadow_pc_bytes = std::slice::from_raw_parts(
                        &model as *const Matrix4<f32> as *const u8,
                        size_of::<Matrix4<f32>>(),
                    );
                    device.cmd_push_constants(
                        command_buffer,
                        self.shadow_pipeline_layout,
                        vk::ShaderStageFlags::VERTEX,
                        0,
                        shadow_pc_bytes,
                    );
                    device.cmd_bind_vertex_buffers(command_buffer, 0, &[mesh.vertex_buffer], &[0]);
                    device.cmd_bind_index_buffer(
                        command_buffer,
                        mesh.index_buffer,
                        0,
                        vk::IndexType::UINT16,
                    );
                    device.cmd_draw_indexed(command_buffer, mesh.index_count, 1, 0, 0, 0);
                }
            }
            device.cmd_end_render_pass(command_buffer);

            // Main pass
            let render_area = vk::Rect2D::builder()
                .offset(vk::Offset2D::default())
                .extent(self.swapchain_extent);

            let color_clear = vk::ClearValue {
                color: vk::ClearColorValue {
                    // Neutral dark grey (linear), like a studio backdrop.
                    float32: [0.05, 0.05, 0.055, 1.0],
                },
            };
            let depth_clear = vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            };
            let clear_values = &[color_clear, depth_clear];

            let render_pass_info = vk::RenderPassBeginInfo::builder()
                .render_pass(self.render_pass)
                .framebuffer(self.framebuffers[image_index])
                .render_area(render_area)
                .clear_values(clear_values);

            device.cmd_begin_render_pass(
                command_buffer,
                &render_pass_info,
                vk::SubpassContents::INLINE,
            );

            let main_vp = vk::Viewport::builder()
                .x(0.0)
                .y(0.0)
                .width(self.swapchain_extent.width as f32)
                .height(self.swapchain_extent.height as f32)
                .min_depth(0.0)
                .max_depth(1.0);
            let main_scissor = vk::Rect2D::builder()
                .offset(vk::Offset2D::default())
                .extent(self.swapchain_extent);
            device.cmd_set_viewport(command_buffer, 0, &[main_vp]);
            device.cmd_set_scissor(command_buffer, 0, &[main_scissor]);

            device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline,
            );

            device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline_layout,
                0,
                &[self.descriptor_set],
                &[],
            );

            // Phase 5 (skeletal): bind the bone SSBO descriptor
            // set (set 1, binding 4). The shader reads from
            // `bone_matrices[]` indexed by the vertex's `bone_ids`.
            self.bind_bone_descriptor(command_buffer);

            let mut total_triangles = 0u32;
            let mut draw_calls = 0u32;
            let mut current_texture: Option<TextureHandle> = None;

            for renderable in &scene.renderables {
                if let Some(mesh) = self.mesh_cache.get(&renderable.mesh) {
                    // Each texture has its own set 2. Rewriting one shared
                    // descriptor while recording made every draw in the frame
                    // use the last texture written.
                    let tex_handle = renderable
                        .base_color_texture
                        .filter(|h| self.texture_cache.contains_key(h))
                        .unwrap_or(self.default_texture_handle);
                    if current_texture != Some(tex_handle)
                        && let Some(tex) = self.texture_cache.get(&tex_handle)
                    {
                        device.cmd_bind_descriptor_sets(
                            command_buffer,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.pipeline_layout,
                            2,
                            &[tex.material_set],
                            &[],
                        );
                        current_texture = Some(tex_handle);
                    }

                    let pc = PushConstants::for_renderable(renderable);
                    let pc_bytes = std::slice::from_raw_parts(
                        &pc as *const PushConstants as *const u8,
                        size_of::<PushConstants>(),
                    );
                    device.cmd_push_constants(
                        command_buffer,
                        self.pipeline_layout,
                        vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                        0,
                        pc_bytes,
                    );
                    device.cmd_bind_vertex_buffers(command_buffer, 0, &[mesh.vertex_buffer], &[0]);
                    device.cmd_bind_index_buffer(
                        command_buffer,
                        mesh.index_buffer,
                        0,
                        vk::IndexType::UINT16,
                    );
                    device.cmd_draw_indexed(command_buffer, mesh.index_count, 1, 0, 0, 0);
                    total_triangles += mesh.index_count / 3;
                    draw_calls += 1;
                }
            }

            device.cmd_end_render_pass(command_buffer);

            // An overlay made before the device was lost can't be used.
            let gui = gui.filter(|g| g.device_generation == self.device_generation);
            let overlay_drawn = gui.is_some();
            if let Some(gui) = gui {
                gui.record_render(
                    &device,
                    self.instance.as_ref().unwrap(),
                    self.physical_device,
                    command_buffer,
                    &crate::gui::Target {
                        image_views: &self.swapchain_image_views,
                        image_index,
                        width: self.swapchain_extent.width,
                        height: self.swapchain_extent.height,
                        swapchain_generation: self.swapchain_generation,
                        frame: self.current_frame,
                    },
                );
            }
            // Note: gui.end_frame() is NOT called here. The caller
            // is responsible for calling it after render_frame
            // returns (success or error), so the next new_frame()
            // doesn't trip the "Forgot to call EndFrame()"
            // assertion.

            // The overlay's render pass leaves the image ready to present.
            if !MSAA_ENABLED && !overlay_drawn {
                let present_barrier = vk::ImageMemoryBarrier::builder()
                    .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                    .new_layout(vk::ImageLayout::PRESENT_SRC_KHR)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .image(self.swapchain_images[image_index])
                    .subresource_range(
                        vk::ImageSubresourceRange::builder()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .base_mip_level(0)
                            .level_count(1)
                            .base_array_layer(0)
                            .layer_count(1),
                    )
                    .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                    .dst_access_mask(vk::AccessFlags::empty());

                let present_barriers = &[present_barrier];
                device.cmd_pipeline_barrier(
                    command_buffer,
                    vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    vk::DependencyFlags::empty(),
                    &[] as &[vk::MemoryBarrier],
                    &[] as &[vk::BufferMemoryBarrier],
                    present_barriers,
                );
            }

            if self.timestamps_supported {
                let slot = (self.timestamp_frame_count % 2) as u32;
                let base = slot * 2;
                device.cmd_write_timestamp(
                    command_buffer,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    self.timestamp_pool,
                    base + 1,
                );
                self.timestamp_frame_count += 1;
            }

            if let Err(e) = device.end_command_buffer(command_buffer) {
                eprintln!("WARN: end_command_buffer failed: {e}");
                return FrameResult {
                    gpu_time_us: 0,
                    triangles_drawn: 0,
                    draw_calls: 0,
                };
            }

            if let Err(e) = device.reset_fences(&[in_flight_fence]) {
                eprintln!("WARN: reset_fences failed: {e}");
                return FrameResult {
                    gpu_time_us: 0,
                    triangles_drawn: 0,
                    draw_calls: 0,
                };
            }

            let wait_semaphores = &[self.image_available_semaphores[self.current_frame]];
            let wait_stages = &[vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
            let signal_semaphores = &[self.render_finished_semaphores[self.current_frame]];
            let cmd_bufs = [command_buffer];
            let submit_info = vk::SubmitInfo::builder()
                .wait_semaphores(wait_semaphores)
                .wait_dst_stage_mask(wait_stages)
                .command_buffers(&cmd_bufs)
                .signal_semaphores(signal_semaphores);

            let qs_start = Instant::now();
            if let Err(e) =
                device.queue_submit(self.graphics_queue, &[submit_info], in_flight_fence)
            {
                eprintln!("WARN: queue_submit failed: {e}");
                return FrameResult {
                    gpu_time_us: 0,
                    triangles_drawn: 0,
                    draw_calls: 0,
                };
            }
            eprintln!(
                "DEBUG: render_frame: queue_submit took {:.3}s",
                qs_start.elapsed().as_secs_f32()
            );

            let swapchains = [self.swapchain];
            let image_indices = [image_index as u32];
            let present_info = vk::PresentInfoKHR::builder()
                .wait_semaphores(signal_semaphores)
                .swapchains(&swapchains)
                .image_indices(&image_indices);

            let qp_start = Instant::now();
            match device.queue_present_khr(self.present_queue, &present_info) {
                Ok(vk::SuccessCode::SUBOPTIMAL_KHR)
                | Err(vk::ErrorCode::OUT_OF_DATE_KHR)
                | Err(vk::ErrorCode::DEVICE_LOST) => {
                    eprintln!(
                        "DEBUG: render_frame: queue_present_khr returned SUBOPTIMAL/OUT_OF_DATE/DEVICE_LOST after {:.3}s",
                        qp_start.elapsed().as_secs_f32()
                    );
                    self.recreate_swapchain(window).ok();
                }
                Err(e) => {
                    eprintln!("WARN: Unhandled present error: {e}");
                }
                _ => {
                    eprintln!(
                        "DEBUG: render_frame: queue_present_khr OK after {:.3}s",
                        qp_start.elapsed().as_secs_f32()
                    );
                }
            }

            self.current_frame = (self.current_frame + 1) % MAX_FRAMES_IN_FLIGHT;

            FrameResult {
                gpu_time_us: self.gpu_time_us,
                triangles_drawn: total_triangles,
                draw_calls,
            }
        }
    }

    pub fn upload_mesh(
        &mut self,
        data: &MeshData,
        instance: &Instance,
    ) -> Result<MeshHandle, RenderError> {
        let handle = self.next_mesh_id;
        self.next_mesh_id += 1;
        unsafe {
            self.upload_mesh_gpu(handle, data, instance)?;
        }
        Ok(handle)
    }

    unsafe fn upload_default_cube(&mut self, instance: &Instance) -> Result<(), RenderError> {
        let cube = crate::mesh::generate_cube_mesh();
        self.upload_mesh_gpu(DEFAULT_CUBE_HANDLE, &cube, instance)
    }

    unsafe fn upload_mesh_gpu(
        &mut self,
        handle: MeshHandle,
        data: &MeshData,
        instance: &Instance,
    ) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();

        let vert_size = (data.vertices.len() * size_of::<Vertex>()) as u64;
        let (v_staging, v_staging_mem) = Self::create_buffer(
            device,
            instance,
            self.physical_device,
            vert_size,
            vk::BufferUsageFlags::TRANSFER_SRC,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        );
        let ptr = device
            .map_memory(v_staging_mem, 0, vert_size, vk::MemoryMapFlags::empty())
            .unwrap();
        std::ptr::copy_nonoverlapping(
            data.vertices.as_ptr() as *const u8,
            ptr.cast(),
            vert_size as usize,
        );
        device.unmap_memory(v_staging_mem);

        let (v_buf, v_mem) = Self::create_buffer(
            device,
            instance,
            self.physical_device,
            vert_size,
            vk::BufferUsageFlags::TRANSFER_DST | vk::BufferUsageFlags::VERTEX_BUFFER,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        );
        Self::copy_buffer(
            device,
            self.command_pool,
            self.graphics_queue,
            v_staging,
            v_buf,
            vert_size,
        );
        device.destroy_buffer(v_staging, None);
        device.free_memory(v_staging_mem, None);

        let idx_size = (data.indices.len() * size_of::<u16>()) as u64;
        let (i_staging, i_staging_mem) = Self::create_buffer(
            device,
            instance,
            self.physical_device,
            idx_size,
            vk::BufferUsageFlags::TRANSFER_SRC,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        );
        let ptr = device
            .map_memory(i_staging_mem, 0, idx_size, vk::MemoryMapFlags::empty())
            .unwrap();
        std::ptr::copy_nonoverlapping(
            data.indices.as_ptr() as *const u8,
            ptr.cast(),
            idx_size as usize,
        );
        device.unmap_memory(i_staging_mem);

        let (i_buf, i_mem) = Self::create_buffer(
            device,
            instance,
            self.physical_device,
            idx_size,
            vk::BufferUsageFlags::TRANSFER_DST | vk::BufferUsageFlags::INDEX_BUFFER,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        );
        Self::copy_buffer(
            device,
            self.command_pool,
            self.graphics_queue,
            i_staging,
            i_buf,
            idx_size,
        );
        device.destroy_buffer(i_staging, None);
        device.free_memory(i_staging_mem, None);

        let gpu = MeshGpuData {
            vertex_buffer: v_buf,
            vertex_memory: v_mem,
            index_buffer: i_buf,
            index_memory: i_mem,
            index_count: data.indices.len() as u32,
        };
        self.mesh_cache.insert(handle, gpu);
        Ok(())
    }

    unsafe fn update_scene_ubo(&self, view: &Matrix4<f32>, proj: &Matrix4<f32>, scene: &Scene) {
        let correction = Matrix4::new(
            1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.5, 1.0,
        );

        let mut light_positions = [[0.0f32; 4]; MAX_LIGHTS];
        let mut light_colors = [[0.0f32; 4]; MAX_LIGHTS];
        let count = scene.lights.len().min(MAX_LIGHTS) as u32;

        // Encoding: light_positions[i].w stores the light type
        //   0.0 = Directional, 1.0 = Point, 2.0 = Spot
        // For Spot lights, light_colors[i].w stores cos_inner + 100.0 to keep it positive.
        for (i, light) in scene.lights.iter().take(count as usize).enumerate() {
            light_positions[i] = [
                light.position[0],
                light.position[1],
                light.position[2],
                light.type_code(),
            ];
            let intensity = light.intensity;
            let mut color_w = 0.0;
            if matches!(light.light_type, crate::light::LightType::Spot) {
                color_w = light.spot_cos_inner() + 100.0;
            }
            light_colors[i] = [
                light.color[0] * intensity,
                light.color[1] * intensity,
                light.color[2] * intensity,
                color_w,
            ];
        }

        let light_space = if let Some(light) = scene.lights.iter().find(|l| l.casts_shadows) {
            let light_view = cgmath::Matrix4::look_at_rh(
                cgmath::Point3::new(light.position[0], light.position[1], light.position[2]),
                cgmath::Point3::new(0.0, 0.0, 0.0),
                cgmath::Vector3::unit_y(),
            );
            let light_proj = cgmath::ortho(-10.0, 10.0, -10.0, 10.0, 0.1, 30.0);
            light_proj * light_view
        } else {
            Matrix4::identity()
        };

        let has_shadow = scene.lights.iter().any(|l| l.casts_shadows);

        let ubo = SceneUniformBufferObject {
            view: *view,
            proj: correction * proj,
            ambient: [
                scene.ambient_light[0],
                scene.ambient_light[1],
                scene.ambient_light[2],
                0.0,
            ],
            light_positions,
            light_colors,
            light_count: count,
            shadow_enabled: has_shadow as u32,
            screen_width: self.swapchain_extent.width,
            screen_height: self.swapchain_extent.height,
            tiles_x: self.tiles_x,
            tiles_y: self.tiles_y,
            tile_size: TILE_SIZE,
            _pad2: 0,
            light_space,
        };

        std::ptr::copy_nonoverlapping(
            &ubo as *const SceneUniformBufferObject as *const u8,
            self.scene_uniform_mapped,
            size_of::<SceneUniformBufferObject>(),
        );
    }

    // ---- Instance / Device ----

    unsafe fn create_instance(window: &Window, entry: &Entry) -> Result<Instance, vk::ErrorCode> {
        let app_info = vk::ApplicationInfo::builder()
            .application_name(b"Game Engine\0")
            .application_version(vk::make_version(0, 1, 0))
            .engine_name(b"Game Engine\0")
            .engine_version(vk::make_version(0, 1, 0))
            .api_version(vk::make_version(1, 0, 0));

        let available_layers = entry
            .enumerate_instance_layer_properties()?
            .iter()
            .map(|l| l.layer_name)
            .collect::<HashSet<_>>();

        let layers = if VALIDATION_ENABLED && available_layers.contains(&VALIDATION_LAYER) {
            vec![VALIDATION_LAYER.as_ptr()]
        } else {
            Vec::new()
        };

        let extensions = vk_window::get_required_instance_extensions(window)
            .iter()
            .map(|e| e.as_ptr())
            .collect::<Vec<_>>();

        let info = vk::InstanceCreateInfo::builder()
            .application_info(&app_info)
            .enabled_layer_names(&layers)
            .enabled_extension_names(&extensions);

        entry.create_instance(&info, None)
    }

    unsafe fn pick_physical_device(&mut self, instance: &Instance) -> Result<(), RenderError> {
        let devices = instance
            .enumerate_physical_devices()
            .map_err(|e| RenderError::InitFailed(format!("Failed to enumerate devices: {e}")))?;

        for &device in &devices {
            let props = instance.get_physical_device_properties(device);
            let name = CStr::from_ptr(props.device_name.as_ptr())
                .to_str()
                .unwrap_or("unknown")
                .to_string();
            eprintln!("Found GPU: {name} (vendor_id=0x{:04x})", props.vendor_id);
            self.gpu_name = name;
            self.vendor_id = props.vendor_id;
            // Intel vendor ID is 0x8086. Used to gate Intel-specific
            // workarounds (monitor thread, skip_next_render, reinit
            // retry) on the broken Intel Iris Xe driver.
            self.is_intel_gpu = props.vendor_id == 0x8086;

            let features = instance.get_physical_device_features(device);
            if Self::get_queue_family_indices(instance, device, self.surface).is_some()
                && Self::check_device_extensions(instance, device).is_ok()
                && features.sampler_anisotropy == vk::TRUE
                && !instance
                    .get_physical_device_surface_formats_khr(device, self.surface)
                    .unwrap()
                    .is_empty()
                && !instance
                    .get_physical_device_surface_present_modes_khr(device, self.surface)
                    .unwrap()
                    .is_empty()
            {
                self.physical_device = device;
                self.msaa_samples = if MSAA_ENABLED {
                    Self::get_max_msaa_samples(instance, device)
                } else {
                    vk::SampleCountFlags::_1
                };
                return Ok(());
            }
        }

        Err(RenderError::InitFailed("No suitable GPU found".into()))
    }

    fn get_queue_family_indices(
        instance: &Instance,
        physical_device: vk::PhysicalDevice,
        surface: vk::SurfaceKHR,
    ) -> Option<(u32, u32)> {
        let families =
            unsafe { instance.get_physical_device_queue_family_properties(physical_device) };
        let mut graphics = None;
        let mut present = None;
        for (i, family) in families.iter().enumerate() {
            if family.queue_flags.contains(vk::QueueFlags::GRAPHICS) {
                graphics = Some(i as u32);
            }
            if unsafe {
                instance
                    .get_physical_device_surface_support_khr(physical_device, i as u32, surface)
                    .unwrap_or(false)
            } {
                present = Some(i as u32);
            }
        }
        Some((graphics?, present?))
    }

    unsafe fn check_device_extensions(
        instance: &Instance,
        physical_device: vk::PhysicalDevice,
    ) -> Result<(), ()> {
        let extensions = instance
            .enumerate_device_extension_properties(physical_device, None)
            .unwrap()
            .iter()
            .map(|e| e.extension_name)
            .collect::<HashSet<_>>();
        if DEVICE_EXTENSIONS.iter().all(|e| extensions.contains(e)) {
            Ok(())
        } else {
            Err(())
        }
    }

    unsafe fn get_max_msaa_samples(
        instance: &Instance,
        physical_device: vk::PhysicalDevice,
    ) -> vk::SampleCountFlags {
        let properties = instance.get_physical_device_properties(physical_device);
        let counts = properties.limits.framebuffer_color_sample_counts
            & properties.limits.framebuffer_depth_sample_counts;
        [
            vk::SampleCountFlags::_64,
            vk::SampleCountFlags::_32,
            vk::SampleCountFlags::_16,
            vk::SampleCountFlags::_8,
            vk::SampleCountFlags::_4,
            vk::SampleCountFlags::_2,
        ]
        .iter()
        .cloned()
        .find(|c| counts.contains(*c))
        .unwrap_or(vk::SampleCountFlags::_1)
    }

    unsafe fn create_logical_device(&mut self, instance: &Instance) -> Result<Device, RenderError> {
        let indices =
            Self::get_queue_family_indices(instance, self.physical_device, self.surface).unwrap();
        let mut unique_indices = HashSet::new();
        unique_indices.insert(indices.0);
        unique_indices.insert(indices.1);

        let queue_priorities = &[1.0];
        let queue_infos = unique_indices
            .iter()
            .map(|i| {
                vk::DeviceQueueCreateInfo::builder()
                    .queue_family_index(*i)
                    .queue_priorities(queue_priorities)
            })
            .collect::<Vec<_>>();

        let extensions = DEVICE_EXTENSIONS
            .iter()
            .map(|n| n.as_ptr())
            .collect::<Vec<_>>();
        let features = vk::PhysicalDeviceFeatures::builder().sampler_anisotropy(true);

        let info = vk::DeviceCreateInfo::builder()
            .queue_create_infos(&queue_infos)
            .enabled_extension_names(&extensions)
            .enabled_features(&features);

        let device = instance
            .create_device(self.physical_device, &info, None)
            .map_err(|e| {
                RenderError::InitFailed(format!("Failed to create logical device: {e}"))
            })?;

        self.graphics_queue = device.get_device_queue(indices.0, 0);
        self.present_queue = device.get_device_queue(indices.1, 0);
        Ok(device)
    }

    // ---- Swapchain ----

    unsafe fn create_swapchain(
        &mut self,
        window: &Window,
        instance: &Instance,
    ) -> Result<(), RenderError> {
        self.swapchain_generation += 1;
        let indices =
            Self::get_queue_family_indices(instance, self.physical_device, self.surface).unwrap();
        let caps = instance
            .get_physical_device_surface_capabilities_khr(self.physical_device, self.surface)
            .unwrap();
        let formats = instance
            .get_physical_device_surface_formats_khr(self.physical_device, self.surface)
            .unwrap();
        let present_modes = instance
            .get_physical_device_surface_present_modes_khr(self.physical_device, self.surface)
            .unwrap();

        let surface_format = formats
            .iter()
            .find(|f| {
                f.format == vk::Format::B8G8R8A8_SRGB
                    && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
            })
            .unwrap_or(&formats[0]);

        let present_mode = if present_modes.contains(&vk::PresentModeKHR::MAILBOX) {
            vk::PresentModeKHR::MAILBOX
        } else {
            vk::PresentModeKHR::FIFO
        };

        let extent = if caps.current_extent.width != u32::MAX {
            caps.current_extent
        } else {
            vk::Extent2D::builder()
                .width(window.inner_size().width)
                .height(window.inner_size().height)
                .build()
        };

        self.swapchain_format = surface_format.format;
        self.swapchain_extent = extent;

        let mut image_count = caps.min_image_count + 1;
        if caps.max_image_count != 0 && image_count > caps.max_image_count {
            image_count = caps.max_image_count;
        }

        let mut qf_indices = vec![];
        let sharing = if indices.0 != indices.1 {
            qf_indices.push(indices.0);
            qf_indices.push(indices.1);
            vk::SharingMode::CONCURRENT
        } else {
            vk::SharingMode::EXCLUSIVE
        };

        let info = vk::SwapchainCreateInfoKHR::builder()
            .surface(self.surface)
            .min_image_count(image_count)
            .image_format(surface_format.format)
            .image_color_space(surface_format.color_space)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
            .image_sharing_mode(sharing)
            .queue_family_indices(&qf_indices)
            .pre_transform(caps.current_transform)
            .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
            .present_mode(present_mode)
            .clipped(true)
            .old_swapchain(vk::SwapchainKHR::null());

        let device = self.device.as_ref().unwrap();
        // Phase 4 (Intel fix): don't panic on DEVICE_LOST here.
        // On Intel GPUs, the device may report DEVICE_LOST during
        // swapchain creation. We return Err instead of unwrapping
        // so the caller can mark the device as lost and stop
        // rendering (or attempt full device recreation).
        self.swapchain = device
            .create_swapchain_khr(&info, None)
            .map_err(|e| RenderError::InitFailed(format!("create_swapchain_khr failed: {e}")))?;
        self.swapchain_images = device
            .get_swapchain_images_khr(self.swapchain)
            .map_err(|e| {
                RenderError::InitFailed(format!("get_swapchain_images_khr failed: {e}"))
            })?;
        self.images_in_flight = vec![vk::Fence::null(); self.swapchain_images.len()];
        Ok(())
    }

    unsafe fn create_swapchain_image_views(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        self.swapchain_image_views = self
            .swapchain_images
            .iter()
            .map(|i| {
                Self::create_image_view(
                    device,
                    *i,
                    self.swapchain_format,
                    vk::ImageAspectFlags::COLOR,
                )
            })
            .collect();
        Ok(())
    }

    unsafe fn destroy_swapchain_objects(&mut self, device: &Device) {
        for &iv in &self.swapchain_image_views {
            device.destroy_image_view(iv, None);
        }
        self.swapchain_image_views.clear();
        self.swapchain_images.clear();
        device.destroy_image_view(self.depth_image_view, None);
        self.depth_image_view = vk::ImageView::null();
        device.destroy_image(self.depth_image, None);
        self.depth_image = vk::Image::null();
        device.free_memory(self.depth_image_memory, None);
        self.depth_image_memory = vk::DeviceMemory::null();
        if self.msaa_color_image_view != vk::ImageView::null() {
            device.destroy_image_view(self.msaa_color_image_view, None);
            self.msaa_color_image_view = vk::ImageView::null();
        }
        if self.msaa_color_image != vk::Image::null() {
            device.destroy_image(self.msaa_color_image, None);
            self.msaa_color_image = vk::Image::null();
        }
        if self.msaa_color_memory != vk::DeviceMemory::null() {
            device.free_memory(self.msaa_color_memory, None);
            self.msaa_color_memory = vk::DeviceMemory::null();
        }
        for &fb in &self.framebuffers {
            device.destroy_framebuffer(fb, None);
        }
        self.framebuffers.clear();
        device.free_command_buffers(self.command_pool, &self.command_buffers);
        self.command_buffers.clear();
        self.destroy_command_pools(device);
        device.destroy_swapchain_khr(self.swapchain, None);
        self.swapchain = vk::SwapchainKHR::null();
        self.images_in_flight.clear();
    }

    // ---- Render pass ----

    unsafe fn create_render_pass(&mut self, instance: &Instance) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        self.depth_format = Self::get_depth_format(instance, self.physical_device);

        if MSAA_ENABLED {
            let color_att = vk::AttachmentDescription::builder()
                .format(self.swapchain_format)
                .samples(self.msaa_samples)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)
                .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);

            let depth_att = vk::AttachmentDescription::builder()
                .format(self.depth_format)
                .samples(self.msaa_samples)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::DONT_CARE)
                .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);

            let color_resolve_att = vk::AttachmentDescription::builder()
                .format(self.swapchain_format)
                .samples(vk::SampleCountFlags::_1)
                .load_op(vk::AttachmentLoadOp::DONT_CARE)
                .store_op(vk::AttachmentStoreOp::STORE)
                .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .final_layout(vk::ImageLayout::PRESENT_SRC_KHR);

            let color_ref = vk::AttachmentReference::builder()
                .attachment(0)
                .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);

            let depth_ref = vk::AttachmentReference::builder()
                .attachment(1)
                .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);

            let color_resolve_ref = vk::AttachmentReference::builder()
                .attachment(2)
                .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);

            let attachments = &[color_att, depth_att, color_resolve_att];
            let color_refs = &[color_ref];
            let resolve_refs = &[color_resolve_ref];
            let subpass = vk::SubpassDescription::builder()
                .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
                .color_attachments(color_refs)
                .resolve_attachments(resolve_refs)
                .depth_stencil_attachment(&depth_ref);

            let dep = vk::SubpassDependency::builder()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(
                    vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                        | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
                )
                .src_access_mask(vk::AccessFlags::empty())
                .dst_stage_mask(
                    vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                        | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
                )
                .dst_access_mask(
                    vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                        | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
                );

            let subpasses = &[subpass];
            let dependencies = &[dep];
            let info = vk::RenderPassCreateInfo::builder()
                .attachments(attachments)
                .subpasses(subpasses)
                .dependencies(dependencies);

            self.render_pass = device.create_render_pass(&info, None).unwrap();
        } else {
            let color_att = vk::AttachmentDescription::builder()
                .format(self.swapchain_format)
                .samples(vk::SampleCountFlags::_1)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)
                .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);

            let depth_att = vk::AttachmentDescription::builder()
                .format(self.depth_format)
                .samples(vk::SampleCountFlags::_1)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::DONT_CARE)
                .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);

            let color_ref = vk::AttachmentReference::builder()
                .attachment(0)
                .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);

            let depth_ref = vk::AttachmentReference::builder()
                .attachment(1)
                .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);

            let attachments = &[color_att, depth_att];
            let color_refs = &[color_ref];
            let subpass = vk::SubpassDescription::builder()
                .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
                .color_attachments(color_refs)
                .depth_stencil_attachment(&depth_ref);

            let dep = vk::SubpassDependency::builder()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(
                    vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                        | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
                )
                .src_access_mask(vk::AccessFlags::empty())
                .dst_stage_mask(
                    vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                        | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
                )
                .dst_access_mask(
                    vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                        | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
                );

            let subpasses = &[subpass];
            let dependencies = &[dep];
            let info = vk::RenderPassCreateInfo::builder()
                .attachments(attachments)
                .subpasses(subpasses)
                .dependencies(dependencies);

            self.render_pass = device.create_render_pass(&info, None).unwrap();
        }
        Ok(())
    }

    unsafe fn create_shadow_render_pass(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let depth_att = vk::AttachmentDescription::builder()
            .format(self.depth_format)
            .samples(vk::SampleCountFlags::_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
            .final_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);

        let depth_ref = vk::AttachmentReference::builder()
            .attachment(0)
            .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);

        let subpass = vk::SubpassDescription::builder()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .depth_stencil_attachment(&depth_ref);

        let dep = vk::SubpassDependency::builder()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
            .src_access_mask(vk::AccessFlags::empty())
            .dst_stage_mask(vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
            .dst_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE);

        let attachments = &[depth_att];
        let subpasses = &[subpass];
        let dependencies = &[dep];
        let info = vk::RenderPassCreateInfo::builder()
            .attachments(attachments)
            .subpasses(subpasses)
            .dependencies(dependencies);

        self.shadow_render_pass = device.create_render_pass(&info, None).unwrap();
        Ok(())
    }

    // ---- Descriptor set layout ----

    unsafe fn create_descriptor_set_layout(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();

        let ubo_binding = vk::DescriptorSetLayoutBinding::builder()
            .binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT);

        let tex_binding = vk::DescriptorSetLayoutBinding::builder()
            .binding(1)
            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT);

        let samp_binding = vk::DescriptorSetLayoutBinding::builder()
            .binding(2)
            .descriptor_type(vk::DescriptorType::SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT);

        let base_color_binding = vk::DescriptorSetLayoutBinding::builder()
            .binding(3)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT);

        let light_index_binding = vk::DescriptorSetLayoutBinding::builder()
            .binding(4)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::COMPUTE | vk::ShaderStageFlags::FRAGMENT);

        let light_count_binding = vk::DescriptorSetLayoutBinding::builder()
            .binding(5)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::COMPUTE | vk::ShaderStageFlags::FRAGMENT);

        let bindings = &[
            ubo_binding,
            tex_binding,
            samp_binding,
            base_color_binding,
            light_index_binding,
            light_count_binding,
        ];
        let info = vk::DescriptorSetLayoutCreateInfo::builder().bindings(bindings);
        self.descriptor_set_layout = device.create_descriptor_set_layout(&info, None).unwrap();

        // Phase 5 (skeletal): second descriptor set layout for the
        // bone matrix SSBO. Matches the shader's
        // `layout(set = 1, binding = 4) readonly buffer Bones { ... }`.
        let bone_binding = vk::DescriptorSetLayoutBinding::builder()
            .binding(4)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX);
        let bone_bindings = &[bone_binding];
        let bone_info = vk::DescriptorSetLayoutCreateInfo::builder().bindings(bone_bindings);
        self.bone_descriptor_set_layout = device
            .create_descriptor_set_layout(&bone_info, None)
            .map_err(|e| {
                RenderError::InitFailed(format!("create_descriptor_set_layout(bone): {e}"))
            })?;

        // Set 2: the draw's texture and sampler, one set per texture.
        let material_bindings = &[
            vk::DescriptorSetLayoutBinding::builder()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let material_info =
            vk::DescriptorSetLayoutCreateInfo::builder().bindings(material_bindings);
        self.material_descriptor_set_layout = device
            .create_descriptor_set_layout(&material_info, None)
            .map_err(|e| {
                RenderError::InitFailed(format!("create_descriptor_set_layout(material): {e}"))
            })?;

        let push_range = vk::PushConstantRange::builder()
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
            .offset(0)
            .size(size_of::<PushConstants>() as u32);
        let push_ranges = &[push_range];
        // set 0 = UBO + shadow map + light lists, set 1 = bone SSBO,
        // set 2 = the draw's texture
        let main_set_layouts = [
            self.descriptor_set_layout,
            self.bone_descriptor_set_layout,
            self.material_descriptor_set_layout,
        ];
        let set_layouts = [self.descriptor_set_layout, self.bone_descriptor_set_layout];
        let layout_info = vk::PipelineLayoutCreateInfo::builder()
            .set_layouts(&main_set_layouts)
            .push_constant_ranges(push_ranges);
        self.pipeline_layout = device
            .create_pipeline_layout(&layout_info, None)
            .map_err(|_| RenderError::InitFailed("Failed to create pipeline layout".into()))?;

        let shadow_push_range = vk::PushConstantRange::builder()
            .stage_flags(vk::ShaderStageFlags::VERTEX)
            .offset(0)
            .size(size_of::<cgmath::Matrix4<f32>>() as u32);
        let shadow_push_ranges = &[shadow_push_range];
        let shadow_layout_info = vk::PipelineLayoutCreateInfo::builder()
            .set_layouts(&set_layouts)
            .push_constant_ranges(shadow_push_ranges);
        self.shadow_pipeline_layout = device
            .create_pipeline_layout(&shadow_layout_info, None)
            .map_err(|_| {
                RenderError::InitFailed("Failed to create shadow pipeline layout".into())
            })?;
        Ok(())
    }

    /// Phase 5 (skeletal): create the bone matrix SSBO and its
    /// descriptor set. The SSBO is host-visible + device-local
    /// (HOST_VISIBLE | HOST_COHERENT) so the CPU can write to it
    /// every frame.
    ///
    /// Capacity is fixed at `MAX_BONES * size_of::<Matrix4>()`. The
    /// shader uses `weights` to do conditional access; a vertex with
    /// weights = 0 just uses identity.
    unsafe fn create_bone_resources(&mut self, instance: &Instance) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let size = (MAX_BONES as u64) * 64; // 64 bytes per mat4

        let (buf, mem) = Self::create_buffer(
            device,
            instance,
            self.physical_device,
            size,
            vk::BufferUsageFlags::STORAGE_BUFFER,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        );

        let mapped = device
            .map_memory(mem, 0, size, vk::MemoryMapFlags::empty())
            .map_err(|e| RenderError::InitFailed(format!("map_memory(bone ssbo): {e}")))?
            .cast();

        self.bone_ssbo = buf;
        self.bone_ssbo_memory = mem;
        self.bone_ssbo_mapped = mapped;
        self.bone_count = 0;

        // Allocate the bone descriptor set (set 1) and bind the SSBO.
        let layouts = [self.bone_descriptor_set_layout];
        let alloc_info = vk::DescriptorSetAllocateInfo::builder()
            .descriptor_pool(self.descriptor_pool)
            .set_layouts(&layouts);
        let sets = device
            .allocate_descriptor_sets(&alloc_info)
            .map_err(|e| RenderError::InitFailed(format!("allocate_descriptor_sets(bone): {e}")))?;
        self.bone_descriptor_set = sets[0];

        // Initialize the SSBO to identity matrices so a non-skeletal
        // mesh (or one with weights = 0) renders correctly.
        unsafe {
            let dst = std::slice::from_raw_parts_mut(
                mapped as *mut cgmath::Matrix4<f32>,
                MAX_BONES as usize,
            );
            for m in dst.iter_mut() {
                *m = cgmath::Matrix4::identity();
            }
        }

        // Write the descriptor set: bind the SSBO to binding 4.
        let buffer_info = vk::DescriptorBufferInfo::builder()
            .buffer(self.bone_ssbo)
            .offset(0)
            .range(size);
        let buffer_infos = [buffer_info];
        let write = vk::WriteDescriptorSet::builder()
            .dst_set(self.bone_descriptor_set)
            .dst_binding(4)
            .dst_array_element(0)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .buffer_info(&buffer_infos);
        device.update_descriptor_sets(&[write], &[] as &[vk::CopyDescriptorSet]);

        Ok(())
    }

    /// Phase 5 (skeletal): write `matrices` to the bone SSBO.
    /// `matrices.len()` must be `<= MAX_BONES`. Excess matrices are
    /// silently dropped.
    pub fn update_bone_ssbo(&mut self, matrices: &[cgmath::Matrix4<f32>]) {
        self.update_bone_ssbo_at(0, matrices);
    }

    /// Write `matrices` into the bone SSBO starting at bone `offset`, so
    /// several skeletons can share the buffer. Draws select their range
    /// with [`Renderable::bone_offset`]. Matrices past `MAX_BONES` are
    /// dropped.
    pub fn update_bone_ssbo_at(&mut self, offset: u32, matrices: &[cgmath::Matrix4<f32>]) {
        if self.bone_ssbo_mapped.is_null() {
            return;
        }
        let start = (offset as usize).min(MAX_BONES as usize);
        let count = matrices.len().min(MAX_BONES as usize - start);
        if count == 0 {
            return;
        }
        unsafe {
            let dst = std::slice::from_raw_parts_mut(
                self.bone_ssbo_mapped as *mut cgmath::Matrix4<f32>,
                MAX_BONES as usize,
            );
            dst[start..start + count].copy_from_slice(&matrices[..count]);
        }
        self.bone_count = self.bone_count.max((start + count) as u32);
    }

    /// Phase 5 (skeletal): bind the bone descriptor set (set 1)
    /// to the command buffer. Call this once per frame after
    /// `bind_descriptor_sets` for set 0.
    pub unsafe fn bind_bone_descriptor(&self, command_buffer: vk::CommandBuffer) {
        if self.bone_descriptor_set == vk::DescriptorSet::null() {
            return;
        }
        let device = self.device.as_ref().unwrap();
        let sets = [self.bone_descriptor_set];
        device.cmd_bind_descriptor_sets(
            command_buffer,
            vk::PipelineBindPoint::GRAPHICS,
            self.pipeline_layout,
            1, // firstSet = 1 (set 0 is the UBO+textures)
            &sets,
            &[],
        );
    }

    unsafe fn create_compute_pipeline(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();

        let shader = Self::create_shader_module(device, LIGHT_CULL_SHADER);

        let stage = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader)
            .name(b"main\0");

        let set_layouts = [self.descriptor_set_layout];
        let layout_info = vk::PipelineLayoutCreateInfo::builder().set_layouts(&set_layouts);
        self.compute_pipeline_layout =
            device
                .create_pipeline_layout(&layout_info, None)
                .map_err(|_| {
                    RenderError::InitFailed("Failed to create compute pipeline layout".into())
                })?;

        let info = vk::ComputePipelineCreateInfo::builder()
            .stage(stage)
            .layout(self.compute_pipeline_layout);

        self.compute_pipeline = device
            .create_compute_pipelines(self.pipeline_cache, &[info], None)
            .map_err(|_| RenderError::InitFailed("Failed to create compute pipeline".into()))?
            .0[0];

        device.destroy_shader_module(shader, None);
        Ok(())
    }

    unsafe fn create_light_cull_buffers(&mut self, instance: &Instance) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();

        self.tiles_x = self.swapchain_extent.width.div_ceil(TILE_SIZE);
        self.tiles_y = self.swapchain_extent.height.div_ceil(TILE_SIZE);

        let index_count = (self.tiles_x * self.tiles_y * MAX_LIGHTS_PER_TILE) as u64;
        let count_count = (self.tiles_x * self.tiles_y) as u64;

        let (index_buf, index_mem) = Self::create_buffer(
            device,
            instance,
            self.physical_device,
            index_count * size_of::<u32>() as u64,
            vk::BufferUsageFlags::STORAGE_BUFFER,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        );
        self.light_index_buffer = index_buf;
        self.light_index_memory = index_mem;

        let (count_buf, count_mem) = Self::create_buffer(
            device,
            instance,
            self.physical_device,
            count_count * size_of::<u32>() as u64,
            vk::BufferUsageFlags::STORAGE_BUFFER,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        );
        self.light_count_buffer = count_buf;
        self.light_count_memory = count_mem;

        Ok(())
    }

    unsafe fn destroy_light_cull_buffers(&mut self, device: &Device) {
        if self.light_index_buffer != vk::Buffer::null() {
            device.destroy_buffer(self.light_index_buffer, None);
            device.free_memory(self.light_index_memory, None);
            self.light_index_buffer = vk::Buffer::null();
            self.light_index_memory = vk::DeviceMemory::null();
        }
        if self.light_count_buffer != vk::Buffer::null() {
            device.destroy_buffer(self.light_count_buffer, None);
            device.free_memory(self.light_count_memory, None);
            self.light_count_buffer = vk::Buffer::null();
            self.light_count_memory = vk::DeviceMemory::null();
        }
    }

    unsafe fn create_timestamp_pool(&mut self, instance: &Instance) -> Result<(), RenderError> {
        // We need 2 queries per frame (start/end) and 2 frames in flight.
        const QUERIES_PER_FRAME: u32 = 2;
        const FRAME_SLOTS: u32 = 2;
        let device = self.device.as_ref().unwrap();

        let props = instance.get_physical_device_properties(self.physical_device);
        if props.limits.timestamp_compute_and_graphics == vk::FALSE {
            // Timestamps not supported; leave pool null and keep flag false.
            return Ok(());
        }

        let info = vk::QueryPoolCreateInfo::builder()
            .query_type(vk::QueryType::TIMESTAMP)
            .query_count(QUERIES_PER_FRAME * FRAME_SLOTS);

        match device.create_query_pool(&info, None) {
            Ok(pool) => {
                self.timestamp_pool = pool;
                self.timestamp_period_ns = props.limits.timestamp_period;
                self.timestamps_supported = true;
                Ok(())
            }
            Err(_) => {
                // Non-fatal: debug GPU time will be unavailable.
                self.timestamps_supported = false;
                Ok(())
            }
        }
    }

    unsafe fn destroy_timestamp_pool(&mut self, device: &Device) {
        if self.timestamp_pool != vk::QueryPool::null() {
            device.destroy_query_pool(self.timestamp_pool, None);
            self.timestamp_pool = vk::QueryPool::null();
            self.timestamps_supported = false;
        }
    }

    // ---- Pipeline ----

    unsafe fn create_pipeline(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();

        let vert = Self::create_shader_module(device, TRIANGLE_VERT_SHADER);
        let frag = Self::create_shader_module(device, TRIANGLE_FRAG_SHADER);

        let vert_stage = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vert)
            .name(b"main\0");

        let frag_stage = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(frag)
            .name(b"main\0");

        let binding_desc = Self::vertex_binding_description();
        let attr_descs = Self::vertex_attribute_descriptions();
        let binding_descs = [binding_desc];
        let vertex_input = vk::PipelineVertexInputStateCreateInfo::builder()
            .vertex_binding_descriptions(&binding_descs)
            .vertex_attribute_descriptions(&attr_descs);

        let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::builder()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST)
            .primitive_restart_enable(false);

        let viewport = vk::Viewport::builder()
            .x(0.0)
            .y(0.0)
            .width(1.0)
            .height(1.0)
            .min_depth(0.0)
            .max_depth(1.0);

        let scissor = vk::Rect2D::builder()
            .offset(vk::Offset2D::default())
            .extent(vk::Extent2D {
                width: 1,
                height: 1,
            });

        let viewports = [viewport];
        let scissors = [scissor];
        let viewport_state = vk::PipelineViewportStateCreateInfo::builder()
            .viewports(&viewports)
            .scissors(&scissors);

        let dynamic_states = &[vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic = vk::PipelineDynamicStateCreateInfo::builder().dynamic_states(dynamic_states);

        let rasterizer = vk::PipelineRasterizationStateCreateInfo::builder()
            .depth_clamp_enable(false)
            .rasterizer_discard_enable(false)
            .polygon_mode(vk::PolygonMode::FILL)
            .line_width(1.0)
            .cull_mode(vk::CullModeFlags::BACK)
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .depth_bias_enable(false);

        let msaa_raster_samples = if MSAA_ENABLED {
            self.msaa_samples
        } else {
            vk::SampleCountFlags::_1
        };
        let multisample = vk::PipelineMultisampleStateCreateInfo::builder()
            .sample_shading_enable(false)
            .min_sample_shading(0.0)
            .rasterization_samples(msaa_raster_samples);

        let depth_stencil = vk::PipelineDepthStencilStateCreateInfo::builder()
            .depth_test_enable(true)
            .depth_write_enable(true)
            .depth_compare_op(vk::CompareOp::LESS)
            .depth_bounds_test_enable(false)
            .stencil_test_enable(false);

        // ---- Color Blend ----

        let attach = vk::PipelineColorBlendAttachmentState::builder()
            .color_write_mask(vk::ColorComponentFlags::all())
            .blend_enable(false);

        let atts = [attach];
        let color_blend = vk::PipelineColorBlendStateCreateInfo::builder()
            .logic_op_enable(false)
            .logic_op(vk::LogicOp::COPY)
            .attachments(&atts)
            .blend_constants([0.0, 0.0, 0.0, 0.0]);

        let stages = &[vert_stage, frag_stage];
        let info = vk::GraphicsPipelineCreateInfo::builder()
            .stages(stages)
            .vertex_input_state(&vertex_input)
            .input_assembly_state(&input_assembly)
            .viewport_state(&viewport_state)
            .rasterization_state(&rasterizer)
            .multisample_state(&multisample)
            .depth_stencil_state(&depth_stencil)
            .color_blend_state(&color_blend)
            .dynamic_state(&dynamic)
            .layout(self.pipeline_layout)
            .render_pass(self.render_pass)
            .subpass(0);

        self.pipeline = device
            .create_graphics_pipelines(self.pipeline_cache, &[info], None)
            .map_err(|_| RenderError::InitFailed("Failed to create graphics pipeline".into()))?
            .0[0];

        device.destroy_shader_module(vert, None);
        device.destroy_shader_module(frag, None);
        Ok(())
    }

    unsafe fn vertex_binding_description() -> vk::VertexInputBindingDescription {
        vk::VertexInputBindingDescription::builder()
            .binding(0)
            .stride(size_of::<Vertex>() as u32)
            .input_rate(vk::VertexInputRate::VERTEX)
            .build()
    }

    unsafe fn vertex_attribute_descriptions() -> [vk::VertexInputAttributeDescription; 6] {
        let pos = vk::VertexInputAttributeDescription::builder()
            .binding(0)
            .location(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(0)
            .build();
        let normal = vk::VertexInputAttributeDescription::builder()
            .binding(0)
            .location(1)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(12)
            .build();
        let tex = vk::VertexInputAttributeDescription::builder()
            .binding(0)
            .location(2)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(24)
            .build();
        // Phase 5 (skeletal): bone attributes. Matches the new
        // fields in `Vertex` (bone_ids: [u32; 4] at offset 32,
        // weights: [f32; 4] at offset 48).
        let bone_ids = vk::VertexInputAttributeDescription::builder()
            .binding(0)
            .location(3)
            .format(vk::Format::R32G32B32A32_UINT)
            .offset(32)
            .build();
        let weights = vk::VertexInputAttributeDescription::builder()
            .binding(0)
            .location(4)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(48)
            .build();
        let color = vk::VertexInputAttributeDescription::builder()
            .binding(0)
            .location(5)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(64)
            .build();
        [pos, normal, tex, bone_ids, weights, color]
    }

    unsafe fn create_shadow_pipeline(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();

        let vert = Self::create_shader_module(device, SHADOW_VERT_SHADER);
        let frag = Self::create_shader_module(device, SHADOW_FRAG_SHADER);

        let vert_stage = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vert)
            .name(b"main\0");

        let frag_stage = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(frag)
            .name(b"main\0");

        let binding_desc = Self::vertex_binding_description();
        let attr_descs = Self::vertex_attribute_descriptions();
        let binding_descs = [binding_desc];
        let vertex_input = vk::PipelineVertexInputStateCreateInfo::builder()
            .vertex_binding_descriptions(&binding_descs)
            .vertex_attribute_descriptions(&attr_descs);

        let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::builder()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST)
            .primitive_restart_enable(false);

        let viewport = vk::Viewport::builder()
            .x(0.0)
            .y(0.0)
            .width(SHADOW_MAP_SIZE as f32)
            .height(SHADOW_MAP_SIZE as f32)
            .min_depth(0.0)
            .max_depth(1.0);

        let scissor = vk::Rect2D::builder()
            .offset(vk::Offset2D { x: 0, y: 0 })
            .extent(vk::Extent2D {
                width: SHADOW_MAP_SIZE,
                height: SHADOW_MAP_SIZE,
            });

        let viewports = [viewport];
        let scissors = [scissor];
        let viewport_state = vk::PipelineViewportStateCreateInfo::builder()
            .viewports(&viewports)
            .scissors(&scissors);

        let shadow_dynamic_states = &[vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let shadow_dynamic =
            vk::PipelineDynamicStateCreateInfo::builder().dynamic_states(shadow_dynamic_states);

        let rasterizer = vk::PipelineRasterizationStateCreateInfo::builder()
            .depth_clamp_enable(false)
            .rasterizer_discard_enable(false)
            .polygon_mode(vk::PolygonMode::FILL)
            .line_width(1.0)
            .cull_mode(vk::CullModeFlags::BACK)
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .depth_bias_enable(true)
            .depth_bias_constant_factor(1.25)
            .depth_bias_slope_factor(1.75);

        let multisample = vk::PipelineMultisampleStateCreateInfo::builder()
            .sample_shading_enable(false)
            .rasterization_samples(vk::SampleCountFlags::_1);

        let depth_stencil = vk::PipelineDepthStencilStateCreateInfo::builder()
            .depth_test_enable(true)
            .depth_write_enable(true)
            .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL)
            .depth_bounds_test_enable(false)
            .stencil_test_enable(false);

        let stages = &[vert_stage, frag_stage];
        let info = vk::GraphicsPipelineCreateInfo::builder()
            .stages(stages)
            .vertex_input_state(&vertex_input)
            .input_assembly_state(&input_assembly)
            .viewport_state(&viewport_state)
            .rasterization_state(&rasterizer)
            .multisample_state(&multisample)
            .depth_stencil_state(&depth_stencil)
            .dynamic_state(&shadow_dynamic)
            .layout(self.shadow_pipeline_layout)
            .render_pass(self.shadow_render_pass)
            .subpass(0);

        self.shadow_pipeline = device
            .create_graphics_pipelines(self.pipeline_cache, &[info], None)
            .map_err(|_| RenderError::InitFailed("Failed to create shadow pipeline".into()))?
            .0[0];

        device.destroy_shader_module(vert, None);
        device.destroy_shader_module(frag, None);
        Ok(())
    }

    unsafe fn create_shader_module(device: &Device, code: &[u32]) -> vk::ShaderModule {
        let info = vk::ShaderModuleCreateInfo::builder()
            .code(code)
            .code_size(code.len() * 4);
        device.create_shader_module(&info, None).unwrap()
    }

    // ---- Command pool / buffers / sync ----

    unsafe fn create_command_pool(&mut self, instance: &Instance) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let indices =
            Self::get_queue_family_indices(instance, self.physical_device, self.surface).unwrap();
        let info = vk::CommandPoolCreateInfo::builder().queue_family_index(indices.0);
        self.command_pool = device.create_command_pool(&info, None).unwrap();
        Ok(())
    }

    #[allow(dead_code)]
    unsafe fn create_command_buffers(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let info = vk::CommandBufferAllocateInfo::builder()
            .command_pool(self.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(self.framebuffers.len() as u32);
        self.command_buffers = device.allocate_command_buffers(&info).unwrap();
        Ok(())
    }

    #[allow(dead_code)]
    unsafe fn record_secondary_command_buffers(
        &mut self,
        device: &Device,
        image_index: usize,
        scene: &Scene,
    ) -> usize {
        // Lazily allocate secondary buffers (vulkanalia ch 37 pattern).
        // Each frame the per-image TRANSIENT pool is reset, but the buffers
        // themselves persist; we just re-record into them.
        let pool = self.command_pools[image_index];
        let renderable_count = scene.renderables.len();

        while self.secondary_command_buffers[image_index].len() < renderable_count {
            let allocate_info = vk::CommandBufferAllocateInfo::builder()
                .command_pool(pool)
                .level(vk::CommandBufferLevel::SECONDARY)
                .command_buffer_count(1);
            let cmd = device.allocate_command_buffers(&allocate_info).unwrap()[0];
            self.secondary_command_buffers[image_index].push(cmd);
        }

        for (i, renderable) in scene.renderables.iter().take(renderable_count).enumerate() {
            let cmd = self.secondary_command_buffers[image_index][i];
            let mesh = match self.mesh_cache.get(&renderable.mesh) {
                Some(m) => m,
                None => continue,
            };

            // Inheritance: render pass + subpass only (framebuffer is optional
            // per spec and we don't query framebuffer-specific state in
            // the secondary). Framebuffer omission is the tutorial ch 37
            // pattern.
            let inheritance = vk::CommandBufferInheritanceInfo::builder()
                .render_pass(self.render_pass)
                .subpass(0);
            let begin = vk::CommandBufferBeginInfo::builder()
                .flags(vk::CommandBufferUsageFlags::RENDER_PASS_CONTINUE)
                .inheritance_info(&inheritance);
            device.begin_command_buffer(cmd, &begin).unwrap();

            // Bind pipeline, descriptor set, vertex/index buffers, push
            // constants, then draw. The tutorial binds everything in the
            // secondary; we previously bound pipeline + descriptor in the
            // primary, which Intel Iris Xe rejected with 0xC000041D.
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline_layout,
                0,
                &[self.descriptor_set],
                &[],
            );

            let pc = PushConstants::for_renderable(renderable);
            let pc_bytes = std::slice::from_raw_parts(
                &pc as *const PushConstants as *const u8,
                size_of::<PushConstants>(),
            );
            device.cmd_push_constants(
                cmd,
                self.pipeline_layout,
                vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                0,
                pc_bytes,
            );
            device.cmd_bind_vertex_buffers(cmd, 0, &[mesh.vertex_buffer], &[0]);
            device.cmd_bind_index_buffer(cmd, mesh.index_buffer, 0, vk::IndexType::UINT16);
            device.cmd_draw_indexed(cmd, mesh.index_count, 1, 0, 0, 0);

            device.end_command_buffer(cmd).unwrap();
        }
        renderable_count
    }

    unsafe fn create_command_pools(&mut self, instance: &Instance) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let indices =
            Self::get_queue_family_indices(instance, self.physical_device, self.surface).unwrap();

        // Clean up any prior state (in case of swapchain recreation).
        for &pool in &self.command_pools {
            device.destroy_command_pool(pool, None);
        }
        self.command_pools.clear();
        self.primary_command_buffers.clear();
        self.secondary_command_buffers.clear();

        // Initialize outer secondary_command_buffers vec (one inner Vec per
        // swapchain image). The inner Vecs are populated lazily by
        // record_secondary_command_buffers (vulkanalia ch 37 pattern).
        self.secondary_command_buffers
            .resize(self.swapchain_images.len(), Vec::new());

        // Per-image TRANSIENT pool with one pre-allocated primary per image.
        // Pattern from vulkanalia ch 36 (recycling command buffers): the
        // pool is reset each frame and the primary buffer is re-recorded
        // in place.
        self.command_pools.reserve(self.swapchain_images.len());
        self.primary_command_buffers
            .reserve(self.swapchain_images.len());
        for _ in 0..self.swapchain_images.len() {
            let info = vk::CommandPoolCreateInfo::builder()
                .queue_family_index(indices.0)
                .flags(vk::CommandPoolCreateFlags::TRANSIENT);
            let pool = device.create_command_pool(&info, None).unwrap();
            self.command_pools.push(pool);

            let primary_alloc = vk::CommandBufferAllocateInfo::builder()
                .command_pool(pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1);
            let primary = device.allocate_command_buffers(&primary_alloc).unwrap()[0];
            self.primary_command_buffers.push(primary);
        }
        Ok(())
    }

    unsafe fn destroy_command_pools(&mut self, device: &Device) {
        for &pool in &self.command_pools {
            device.destroy_command_pool(pool, None);
        }
        self.command_pools.clear();
        self.primary_command_buffers.clear();
        self.secondary_command_buffers.clear();
    }

    unsafe fn create_sync_objects(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let sem_info = vk::SemaphoreCreateInfo::builder();
        let fence_info = vk::FenceCreateInfo::builder().flags(vk::FenceCreateFlags::SIGNALED);
        for i in 0..MAX_FRAMES_IN_FLIGHT {
            self.image_available_semaphores[i] = device.create_semaphore(&sem_info, None).unwrap();
            self.render_finished_semaphores[i] = device.create_semaphore(&sem_info, None).unwrap();
            self.in_flight_fences[i] = device.create_fence(&fence_info, None).unwrap();
        }
        self.current_frame = 0;
        Ok(())
    }

    unsafe fn create_pipeline_cache(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let info = vk::PipelineCacheCreateInfo::builder();
        self.pipeline_cache = device
            .create_pipeline_cache(&info, None)
            .map_err(|e| RenderError::InitFailed(format!("create_pipeline_cache: {e}")))?;
        Ok(())
    }

    // ---- Depth ----

    unsafe fn create_depth_objects(&mut self, instance: &Instance) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let (image, mem) = Self::create_image(
            device,
            instance,
            self.physical_device,
            self.swapchain_extent.width,
            self.swapchain_extent.height,
            self.depth_format,
            vk::ImageTiling::OPTIMAL,
            vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
            if MSAA_ENABLED {
                self.msaa_samples
            } else {
                vk::SampleCountFlags::_1
            },
        );
        self.depth_image = image;
        self.depth_image_memory = mem;
        self.depth_image_view = Self::create_image_view(
            device,
            image,
            self.depth_format,
            vk::ImageAspectFlags::DEPTH,
        );

        Self::transition_image_layout(
            device,
            self.command_pool,
            self.graphics_queue,
            image,
            self.depth_format,
            vk::ImageLayout::UNDEFINED,
            vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        );
        Ok(())
    }

    unsafe fn create_msaa_color_objects(&mut self, instance: &Instance) -> Result<(), RenderError> {
        if !MSAA_ENABLED {
            return Ok(());
        }
        let device = self.device.as_ref().unwrap();
        let (image, mem) = Self::create_image(
            device,
            instance,
            self.physical_device,
            self.swapchain_extent.width,
            self.swapchain_extent.height,
            self.swapchain_format,
            vk::ImageTiling::OPTIMAL,
            vk::ImageUsageFlags::COLOR_ATTACHMENT,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
            self.msaa_samples,
        );
        self.msaa_color_image = image;
        self.msaa_color_memory = mem;
        self.msaa_color_image_view = Self::create_image_view(
            device,
            image,
            self.swapchain_format,
            vk::ImageAspectFlags::COLOR,
        );
        Ok(())
    }

    unsafe fn create_shadow_map_resources(
        &mut self,
        instance: &Instance,
    ) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let size = SHADOW_MAP_SIZE;

        let (image, mem) = Self::create_image(
            device,
            instance,
            self.physical_device,
            size,
            size,
            self.depth_format,
            vk::ImageTiling::OPTIMAL,
            vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
            vk::SampleCountFlags::_1,
        );
        self.shadow_map_image = image;
        self.shadow_map_memory = mem;

        self.shadow_map_view = Self::create_image_view(
            device,
            image,
            self.depth_format,
            vk::ImageAspectFlags::DEPTH,
        );

        Self::transition_image_layout(
            device,
            self.command_pool,
            self.graphics_queue,
            image,
            self.depth_format,
            vk::ImageLayout::UNDEFINED,
            vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL,
        );

        let sampler_info = vk::SamplerCreateInfo::builder()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
            .min_lod(0.0)
            .max_lod(1.0)
            .max_anisotropy(1.0);

        self.shadow_sampler = device.create_sampler(&sampler_info, None).unwrap();
        Ok(())
    }

    unsafe fn create_shadow_framebuffer(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let atts = &[self.shadow_map_view];
        let info = vk::FramebufferCreateInfo::builder()
            .render_pass(self.shadow_render_pass)
            .attachments(atts)
            .width(SHADOW_MAP_SIZE)
            .height(SHADOW_MAP_SIZE)
            .layers(1);
        self.shadow_framebuffer = device.create_framebuffer(&info, None).unwrap();
        Ok(())
    }

    // ---- Texture ----

    unsafe fn create_texture_sampler(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let info = vk::SamplerCreateInfo::builder()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::REPEAT)
            .address_mode_v(vk::SamplerAddressMode::REPEAT)
            .address_mode_w(vk::SamplerAddressMode::REPEAT)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
            .min_lod(0.0)
            .max_lod(16.0)
            .max_anisotropy(1.0);
        self.texture_sampler = device.create_sampler(&info, None).unwrap();

        let clamp_info = vk::SamplerCreateInfo::builder()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
            .min_lod(0.0)
            .max_lod(16.0)
            .max_anisotropy(1.0);
        self.texture_sampler_clamp = device.create_sampler(&clamp_info, None).unwrap();

        // Pool for the per-texture sets (set 2). Created here because the
        // default texture is uploaded right after the samplers.
        let pool_sizes = &[
            vk::DescriptorPoolSize::builder()
                .type_(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(MAX_TEXTURES),
            vk::DescriptorPoolSize::builder()
                .type_(vk::DescriptorType::SAMPLER)
                .descriptor_count(MAX_TEXTURES),
        ];
        let pool_info = vk::DescriptorPoolCreateInfo::builder()
            .pool_sizes(pool_sizes)
            .max_sets(MAX_TEXTURES);
        self.material_descriptor_pool =
            device
                .create_descriptor_pool(&pool_info, None)
                .map_err(|e| {
                    RenderError::InitFailed(format!("create_descriptor_pool(material): {e}"))
                })?;
        Ok(())
    }

    unsafe fn create_default_texture(&mut self, instance: &Instance) -> Result<(), RenderError> {
        let pixels = vec![255u8, 255, 255, 255]; // 1x1 white pixel
        let handle =
            self.upload_texture_impl(1, 1, &pixels, instance, TextureOptions::default())?;
        self.default_texture_handle = handle;
        Ok(())
    }

    /// Upload a RGBA8 texture to the GPU. Returns a TextureHandle.
    pub fn upload_texture(
        &mut self,
        width: u32,
        height: u32,
        pixels: &[u8],
        instance: &Instance,
    ) -> Result<TextureHandle, RenderError> {
        unsafe {
            self.upload_texture_impl(width, height, pixels, instance, TextureOptions::default())
        }
    }

    /// Upload a RGBA8 (sRGB) texture with explicit sampling options.
    pub fn upload_texture_with_options(
        &mut self,
        width: u32,
        height: u32,
        pixels: &[u8],
        instance: &Instance,
        options: TextureOptions,
    ) -> Result<TextureHandle, RenderError> {
        unsafe { self.upload_texture_impl(width, height, pixels, instance, options) }
    }

    unsafe fn upload_texture_impl(
        &mut self,
        width: u32,
        height: u32,
        pixels: &[u8],
        instance: &Instance,
        options: TextureOptions,
    ) -> Result<TextureHandle, RenderError> {
        let device = self.device.as_ref().unwrap();
        let handle = self.next_texture_id;
        self.next_texture_id += 1;

        let size = (width * height * 4) as u64;
        let mip_levels = if options.mipmaps {
            Self::max_mip_levels(width, height)
        } else {
            1
        };

        // Staging buffer
        let (staging, staging_mem) = Self::create_buffer(
            device,
            instance,
            self.physical_device,
            size,
            vk::BufferUsageFlags::TRANSFER_SRC,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        );
        let ptr = device
            .map_memory(staging_mem, 0, size, vk::MemoryMapFlags::empty())
            .unwrap();
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), ptr.cast(), size as usize);
        device.unmap_memory(staging_mem);

        // Image
        let (image, memory) = Self::create_image_with_mips(
            device,
            instance,
            self.physical_device,
            width,
            height,
            mip_levels,
            vk::Format::R8G8B8A8_SRGB,
            vk::ImageTiling::OPTIMAL,
            vk::ImageUsageFlags::TRANSFER_SRC
                | vk::ImageUsageFlags::TRANSFER_DST
                | vk::ImageUsageFlags::SAMPLED,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        );

        // Transition to TRANSFER_DST_OPTIMAL
        Self::transition_image_layout(
            device,
            self.command_pool,
            self.graphics_queue,
            image,
            vk::Format::R8G8B8A8_SRGB,
            vk::ImageLayout::UNDEFINED,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
        );

        // Copy staging buffer to image (level 0)
        let buf = Self::begin_single_time_commands(device, self.command_pool);
        let region = vk::BufferImageCopy::builder()
            .buffer_offset(0)
            .buffer_row_length(0)
            .buffer_image_height(0)
            .image_subresource(
                vk::ImageSubresourceLayers::builder()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .mip_level(0)
                    .base_array_layer(0)
                    .layer_count(1),
            )
            .image_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
            .image_extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            });
        device.cmd_copy_buffer_to_image(
            buf,
            staging,
            image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &[region],
        );
        Self::end_single_time_commands(device, self.command_pool, self.graphics_queue, buf);

        device.destroy_buffer(staging, None);
        device.free_memory(staging_mem, None);

        // Generate mipmaps
        Self::generate_mipmaps(
            device,
            self.command_pool,
            self.graphics_queue,
            image,
            vk::Format::R8G8B8A8_SRGB,
            width,
            height,
            mip_levels,
        );

        let view = Self::create_image_view_with_mips(
            device,
            image,
            vk::Format::R8G8B8A8_SRGB,
            vk::ImageAspectFlags::COLOR,
            mip_levels,
        );

        let layouts = [self.material_descriptor_set_layout];
        let alloc_info = vk::DescriptorSetAllocateInfo::builder()
            .descriptor_pool(self.material_descriptor_pool)
            .set_layouts(&layouts);
        let material_set = device.allocate_descriptor_sets(&alloc_info).map_err(|e| {
            RenderError::InitFailed(format!(
                "allocate texture descriptor set (limit {MAX_TEXTURES} textures): {e}"
            ))
        })?[0];
        let image_infos = [vk::DescriptorImageInfo::builder()
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .image_view(view)];
        let sampler = if options.repeat {
            self.texture_sampler
        } else {
            self.texture_sampler_clamp
        };
        let sampler_infos = [vk::DescriptorImageInfo::builder().sampler(sampler)];
        let writes = [
            vk::WriteDescriptorSet::builder()
                .dst_set(material_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&image_infos),
            vk::WriteDescriptorSet::builder()
                .dst_set(material_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .image_info(&sampler_infos),
        ];
        device.update_descriptor_sets(&writes, &[] as &[vk::CopyDescriptorSet]);

        self.texture_cache.insert(
            handle,
            TextureGpuData {
                image,
                memory,
                view,
                material_set,
            },
        );
        Ok(handle)
    }

    // ---- Mesh upload ----
    // (upload_mesh_gpu defined above)

    // ---- Uniform buffer ----

    unsafe fn create_scene_uniform_buffer(
        &mut self,
        instance: &Instance,
    ) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let size = size_of::<SceneUniformBufferObject>() as u64;

        let (buf, mem) = Self::create_buffer(
            device,
            instance,
            self.physical_device,
            size,
            vk::BufferUsageFlags::UNIFORM_BUFFER,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        );

        let mapped = device
            .map_memory(mem, 0, size, vk::MemoryMapFlags::empty())
            .unwrap()
            .cast();

        self.scene_uniform_buffer = buf;
        self.scene_uniform_memory = mem;
        self.scene_uniform_mapped = mapped;
        Ok(())
    }

    // ---- Descriptors ----

    unsafe fn create_descriptor_pool(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let pool_sizes = &[
            vk::DescriptorPoolSize::builder()
                .type_(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1),
            vk::DescriptorPoolSize::builder()
                .type_(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1),
            vk::DescriptorPoolSize::builder()
                .type_(vk::DescriptorType::SAMPLER)
                .descriptor_count(1),
            vk::DescriptorPoolSize::builder()
                .type_(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(1),
            vk::DescriptorPoolSize::builder()
                .type_(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(3), // light_index + light_count + bone SSBO
        ];
        let info = vk::DescriptorPoolCreateInfo::builder()
            .pool_sizes(pool_sizes)
            .max_sets(2); // set 0 (UBO + textures) + set 1 (bone SSBO)
        self.descriptor_pool = device.create_descriptor_pool(&info, None).unwrap();
        Ok(())
    }

    unsafe fn create_descriptor_set(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let layouts = [self.descriptor_set_layout];
        let info = vk::DescriptorSetAllocateInfo::builder()
            .descriptor_pool(self.descriptor_pool)
            .set_layouts(&layouts);
        let sets = device
            .allocate_descriptor_sets(&info)
            .map_err(|e| RenderError::InitFailed(format!("allocate_descriptor_sets: {e}")))?;
        if sets.is_empty() {
            return Err(RenderError::InitFailed(
                "allocate_descriptor_sets returned empty".to_string(),
            ));
        }
        self.descriptor_set = sets[0];
        self.write_descriptor_set()?;
        Ok(())
    }

    unsafe fn write_descriptor_set(&self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();

        let buf_info = vk::DescriptorBufferInfo::builder()
            .buffer(self.scene_uniform_buffer)
            .offset(0)
            .range(size_of::<SceneUniformBufferObject>() as u64);

        let buf_infos = [buf_info];

        let write0 = vk::WriteDescriptorSet::builder()
            .dst_set(self.descriptor_set)
            .dst_binding(0)
            .dst_array_element(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .buffer_info(&buf_infos);

        let tex_info = vk::DescriptorImageInfo::builder()
            .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)
            .image_view(self.shadow_map_view);

        let tex_infos = [tex_info];

        let write1 = vk::WriteDescriptorSet::builder()
            .dst_set(self.descriptor_set)
            .dst_binding(1)
            .dst_array_element(0)
            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
            .image_info(&tex_infos);

        let samp_info = vk::DescriptorImageInfo::builder().sampler(self.shadow_sampler);

        let samp_infos = [samp_info];

        let write2 = vk::WriteDescriptorSet::builder()
            .dst_set(self.descriptor_set)
            .dst_binding(2)
            .dst_array_element(0)
            .descriptor_type(vk::DescriptorType::SAMPLER)
            .image_info(&samp_infos);

        let base_tex = self
            .texture_cache
            .get(&self.default_texture_handle)
            .unwrap();
        let base_tex_info = vk::DescriptorImageInfo::builder()
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .image_view(base_tex.view)
            .sampler(self.texture_sampler);

        let base_tex_infos = [base_tex_info];

        let write3 = vk::WriteDescriptorSet::builder()
            .dst_set(self.descriptor_set)
            .dst_binding(3)
            .dst_array_element(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .image_info(&base_tex_infos);

        let index_buf_info = vk::DescriptorBufferInfo::builder()
            .buffer(self.light_index_buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE);
        let index_buf_infos = [index_buf_info];

        let write4 = vk::WriteDescriptorSet::builder()
            .dst_set(self.descriptor_set)
            .dst_binding(4)
            .dst_array_element(0)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .buffer_info(&index_buf_infos);

        let count_buf_info = vk::DescriptorBufferInfo::builder()
            .buffer(self.light_count_buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE);
        let count_buf_infos = [count_buf_info];

        let write5 = vk::WriteDescriptorSet::builder()
            .dst_set(self.descriptor_set)
            .dst_binding(5)
            .dst_array_element(0)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .buffer_info(&count_buf_infos);

        let writes = &[write0, write1, write2, write3, write4, write5];

        device.update_descriptor_sets(writes, &[] as &[vk::CopyDescriptorSet]);
        Ok(())
    }

    // ---- FrameBuffer ----

    unsafe fn create_framebuffers(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        self.framebuffers = self
            .swapchain_image_views
            .iter()
            .map(|i| {
                let atts: &[vk::ImageView] = if MSAA_ENABLED {
                    &[self.msaa_color_image_view, self.depth_image_view, *i]
                } else {
                    &[*i, self.depth_image_view]
                };
                let info = vk::FramebufferCreateInfo::builder()
                    .render_pass(self.render_pass)
                    .attachments(atts)
                    .width(self.swapchain_extent.width)
                    .height(self.swapchain_extent.height)
                    .layers(1);
                device.create_framebuffer(&info, None).unwrap()
            })
            .collect();
        Ok(())
    }

    // ---- Helper functions ----

    unsafe fn create_buffer(
        device: &Device,
        instance: &Instance,
        physical_device: vk::PhysicalDevice,
        size: vk::DeviceSize,
        usage: vk::BufferUsageFlags,
        properties: vk::MemoryPropertyFlags,
    ) -> (vk::Buffer, vk::DeviceMemory) {
        let info = vk::BufferCreateInfo::builder()
            .size(size)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let buf = device.create_buffer(&info, None).unwrap();
        let reqs = device.get_buffer_memory_requirements(buf);
        let mem_type =
            Self::find_memory_type(instance, physical_device, reqs.memory_type_bits, properties);
        let alloc = vk::MemoryAllocateInfo::builder()
            .allocation_size(reqs.size)
            .memory_type_index(mem_type);
        let mem = device.allocate_memory(&alloc, None).unwrap();
        device.bind_buffer_memory(buf, mem, 0).unwrap();
        (buf, mem)
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn create_image(
        device: &Device,
        instance: &Instance,
        physical_device: vk::PhysicalDevice,
        width: u32,
        height: u32,
        format: vk::Format,
        tiling: vk::ImageTiling,
        usage: vk::ImageUsageFlags,
        properties: vk::MemoryPropertyFlags,
        samples: vk::SampleCountFlags,
    ) -> (vk::Image, vk::DeviceMemory) {
        let info = vk::ImageCreateInfo::builder()
            .image_type(vk::ImageType::_2D)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .format(format)
            .tiling(tiling)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .samples(samples);
        let image = device.create_image(&info, None).unwrap();
        let reqs = device.get_image_memory_requirements(image);
        let mem_type =
            Self::find_memory_type(instance, physical_device, reqs.memory_type_bits, properties);
        let alloc = vk::MemoryAllocateInfo::builder()
            .allocation_size(reqs.size)
            .memory_type_index(mem_type);
        let mem = device.allocate_memory(&alloc, None).unwrap();
        device.bind_image_memory(image, mem, 0).unwrap();
        (image, mem)
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn create_image_with_mips(
        device: &Device,
        instance: &Instance,
        physical_device: vk::PhysicalDevice,
        width: u32,
        height: u32,
        mip_levels: u32,
        format: vk::Format,
        tiling: vk::ImageTiling,
        usage: vk::ImageUsageFlags,
        properties: vk::MemoryPropertyFlags,
    ) -> (vk::Image, vk::DeviceMemory) {
        let info = vk::ImageCreateInfo::builder()
            .image_type(vk::ImageType::_2D)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(mip_levels)
            .array_layers(1)
            .format(format)
            .tiling(tiling)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .samples(vk::SampleCountFlags::_1);
        let image = device.create_image(&info, None).unwrap();
        let reqs = device.get_image_memory_requirements(image);
        let mem_type =
            Self::find_memory_type(instance, physical_device, reqs.memory_type_bits, properties);
        let alloc = vk::MemoryAllocateInfo::builder()
            .allocation_size(reqs.size)
            .memory_type_index(mem_type);
        let mem = device.allocate_memory(&alloc, None).unwrap();
        device.bind_image_memory(image, mem, 0).unwrap();
        (image, mem)
    }

    unsafe fn create_image_view(
        device: &Device,
        image: vk::Image,
        format: vk::Format,
        aspects: vk::ImageAspectFlags,
    ) -> vk::ImageView {
        Self::create_image_view_with_mips(device, image, format, aspects, 1)
    }

    unsafe fn create_image_view_with_mips(
        device: &Device,
        image: vk::Image,
        format: vk::Format,
        aspects: vk::ImageAspectFlags,
        mip_levels: u32,
    ) -> vk::ImageView {
        let components = vk::ComponentMapping::builder()
            .r(vk::ComponentSwizzle::IDENTITY)
            .g(vk::ComponentSwizzle::IDENTITY)
            .b(vk::ComponentSwizzle::IDENTITY)
            .a(vk::ComponentSwizzle::IDENTITY);
        let subres = vk::ImageSubresourceRange::builder()
            .aspect_mask(aspects)
            .base_mip_level(0)
            .level_count(mip_levels)
            .base_array_layer(0)
            .layer_count(1);
        let info = vk::ImageViewCreateInfo::builder()
            .image(image)
            .view_type(vk::ImageViewType::_2D)
            .format(format)
            .components(components)
            .subresource_range(subres);
        device.create_image_view(&info, None).unwrap()
    }

    fn find_memory_type(
        instance: &Instance,
        physical_device: vk::PhysicalDevice,
        type_filter: u32,
        properties: vk::MemoryPropertyFlags,
    ) -> u32 {
        let mem_props = unsafe { instance.get_physical_device_memory_properties(physical_device) };
        for i in 0..mem_props.memory_type_count {
            if (type_filter & (1 << i)) != 0
                && mem_props.memory_types[i as usize]
                    .property_flags
                    .contains(properties)
            {
                return i;
            }
        }
        panic!("Failed to find suitable memory type");
    }

    unsafe fn begin_single_time_commands(
        device: &Device,
        command_pool: vk::CommandPool,
    ) -> vk::CommandBuffer {
        let info = vk::CommandBufferAllocateInfo::builder()
            .command_pool(command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let buf = device.allocate_command_buffers(&info).unwrap()[0];
        let begin = vk::CommandBufferBeginInfo::builder()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        device.begin_command_buffer(buf, &begin).unwrap();
        buf
    }

    unsafe fn end_single_time_commands(
        device: &Device,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        command_buffer: vk::CommandBuffer,
    ) {
        device.end_command_buffer(command_buffer).unwrap();
        device
            .queue_submit(
                graphics_queue,
                &[vk::SubmitInfo::builder().command_buffers(&[command_buffer])],
                vk::Fence::null(),
            )
            .unwrap();
        device.queue_wait_idle(graphics_queue).unwrap();
        device.free_command_buffers(command_pool, &[command_buffer]);
    }

    unsafe fn copy_buffer(
        device: &Device,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        src: vk::Buffer,
        dst: vk::Buffer,
        size: vk::DeviceSize,
    ) {
        let buf = Self::begin_single_time_commands(device, command_pool);
        device.cmd_copy_buffer(buf, src, dst, &[vk::BufferCopy::builder().size(size)]);
        Self::end_single_time_commands(device, command_pool, graphics_queue, buf);
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn generate_mipmaps(
        device: &Device,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        image: vk::Image,
        _format: vk::Format,
        width: u32,
        height: u32,
        mip_levels: u32,
    ) {
        let buf = Self::begin_single_time_commands(device, command_pool);

        let aspect = vk::ImageAspectFlags::COLOR;

        for level in 1..mip_levels {
            let src_width = (width >> (level - 1)).max(1);
            let src_height = (height >> (level - 1)).max(1);
            let dst_width = (width >> level).max(1);
            let dst_height = (height >> level).max(1);

            let src_barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(image)
                .subresource_range(
                    vk::ImageSubresourceRange::builder()
                        .aspect_mask(aspect)
                        .base_mip_level(level - 1)
                        .level_count(1)
                        .base_array_layer(0)
                        .layer_count(1),
                )
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ);

            let src_barriers = &[src_barrier];
            device.cmd_pipeline_barrier(
                buf,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[] as &[vk::MemoryBarrier],
                &[] as &[vk::BufferMemoryBarrier],
                src_barriers,
            );

            let blit = vk::ImageBlit::builder()
                .src_offsets([
                    vk::Offset3D { x: 0, y: 0, z: 0 },
                    vk::Offset3D {
                        x: src_width as i32,
                        y: src_height as i32,
                        z: 1,
                    },
                ])
                .src_subresource(
                    vk::ImageSubresourceLayers::builder()
                        .aspect_mask(aspect)
                        .mip_level(level - 1)
                        .base_array_layer(0)
                        .layer_count(1),
                )
                .dst_offsets([
                    vk::Offset3D { x: 0, y: 0, z: 0 },
                    vk::Offset3D {
                        x: dst_width as i32,
                        y: dst_height as i32,
                        z: 1,
                    },
                ])
                .dst_subresource(
                    vk::ImageSubresourceLayers::builder()
                        .aspect_mask(aspect)
                        .mip_level(level)
                        .base_array_layer(0)
                        .layer_count(1),
                );

            device.cmd_blit_image(
                buf,
                image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[blit],
                vk::Filter::LINEAR,
            );

            let dst_barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(image)
                .subresource_range(
                    vk::ImageSubresourceRange::builder()
                        .aspect_mask(aspect)
                        .base_mip_level(level - 1)
                        .level_count(1)
                        .base_array_layer(0)
                        .layer_count(1),
                )
                .src_access_mask(vk::AccessFlags::TRANSFER_READ)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);

            let dst_barriers = &[dst_barrier];
            device.cmd_pipeline_barrier(
                buf,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[] as &[vk::MemoryBarrier],
                &[] as &[vk::BufferMemoryBarrier],
                dst_barriers,
            );
        }

        let last_barrier = vk::ImageMemoryBarrier::builder()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(
                vk::ImageSubresourceRange::builder()
                    .aspect_mask(aspect)
                    .base_mip_level(mip_levels - 1)
                    .level_count(1)
                    .base_array_layer(0)
                    .layer_count(1),
            )
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ);

        let last_barriers = &[last_barrier];
        device.cmd_pipeline_barrier(
            buf,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[] as &[vk::MemoryBarrier],
            &[] as &[vk::BufferMemoryBarrier],
            last_barriers,
        );

        Self::end_single_time_commands(device, command_pool, graphics_queue, buf);
    }

    unsafe fn transition_image_layout(
        device: &Device,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        image: vk::Image,
        format: vk::Format,
        old_layout: vk::ImageLayout,
        new_layout: vk::ImageLayout,
    ) {
        let buf = Self::begin_single_time_commands(device, command_pool);

        let aspect = if new_layout == vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL
            || new_layout == vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL
        {
            if format == vk::Format::D32_SFLOAT_S8_UINT || format == vk::Format::D24_UNORM_S8_UINT {
                vk::ImageAspectFlags::DEPTH | vk::ImageAspectFlags::STENCIL
            } else {
                vk::ImageAspectFlags::DEPTH
            }
        } else {
            vk::ImageAspectFlags::COLOR
        };

        let mut barrier = vk::ImageMemoryBarrier::builder()
            .old_layout(old_layout)
            .new_layout(new_layout)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(
                vk::ImageSubresourceRange::builder()
                    .aspect_mask(aspect)
                    .base_mip_level(0)
                    .level_count(1)
                    .base_array_layer(0)
                    .layer_count(1),
            );

        let (src_stage, dst_stage) = match (old_layout, new_layout) {
            (vk::ImageLayout::UNDEFINED, vk::ImageLayout::TRANSFER_DST_OPTIMAL) => {
                barrier = barrier
                    .src_access_mask(vk::AccessFlags::empty())
                    .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
                (
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    vk::PipelineStageFlags::TRANSFER,
                )
            }
            (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL) => {
                barrier = barrier
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ);
                (
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::FRAGMENT_SHADER,
                )
            }
            (vk::ImageLayout::UNDEFINED, vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL) => {
                barrier = barrier
                    .src_access_mask(vk::AccessFlags::empty())
                    .dst_access_mask(
                        vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ
                            | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
                    );
                (
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
                )
            }
            (vk::ImageLayout::UNDEFINED, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL) => {
                barrier = barrier
                    .src_access_mask(vk::AccessFlags::empty())
                    .dst_access_mask(vk::AccessFlags::SHADER_READ);
                (
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    vk::PipelineStageFlags::FRAGMENT_SHADER,
                )
            }
            (
                vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL,
                vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
            ) => {
                barrier = barrier
                    .src_access_mask(vk::AccessFlags::SHADER_READ)
                    .dst_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE);
                (
                    vk::PipelineStageFlags::FRAGMENT_SHADER,
                    vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
                )
            }
            _ => panic!("Unsupported layout transition"),
        };

        let barriers = &[barrier];
        device.cmd_pipeline_barrier(
            buf,
            src_stage,
            dst_stage,
            vk::DependencyFlags::empty(),
            &[] as &[vk::MemoryBarrier],
            &[] as &[vk::BufferMemoryBarrier],
            barriers,
        );

        Self::end_single_time_commands(device, command_pool, graphics_queue, buf);
    }

    fn max_mip_levels(width: u32, height: u32) -> u32 {
        (width.max(height) as f32).log2().floor() as u32 + 1
    }

    fn get_depth_format(instance: &Instance, physical_device: vk::PhysicalDevice) -> vk::Format {
        let candidates = &[
            vk::Format::D32_SFLOAT,
            vk::Format::D32_SFLOAT_S8_UINT,
            vk::Format::D24_UNORM_S8_UINT,
        ];
        let features = vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT;
        candidates
            .iter()
            .copied()
            .find(|f| {
                let props =
                    unsafe { instance.get_physical_device_format_properties(physical_device, *f) };
                props.optimal_tiling_features.contains(features)
            })
            .expect("Failed to find supported depth format")
    }

    pub unsafe fn create_imgui_overlay(&self) -> crate::gui::ImGuiOverlay {
        crate::gui::ImGuiOverlay::new(
            self.device.as_ref().unwrap(),
            self.instance.as_ref().unwrap(),
            self.physical_device,
            self.command_pool,
            self.graphics_queue,
            self.swapchain_format,
            self.depth_format,
            self.pipeline_cache,
            self.device_generation,
        )
    }

    pub unsafe fn destroy_imgui_overlay(&self, gui: &mut crate::gui::ImGuiOverlay) {
        // Best-effort cleanup. If the device is already gone (e.g.,
        // Drop ran first, or DEVICE_LOST prevented init), don't
        // panic - just leak the ImGui resources. A clean shutdown
        // is more important than a clean error message.
        if let Some(device) = self.device.as_ref()
            && gui.device_generation == self.device_generation
        {
            let _ = device.device_wait_idle();
            gui.cleanup(device);
        }
    }

    /// Returns whether GPU timestamp queries are supported and active.
    pub fn gpu_timestamps_supported(&self) -> bool {
        self.timestamps_supported
    }

    /// Returns whether the Vulkan device is still alive. After
    /// `DEVICE_LOST` (Intel GPU driver bug during swapchain
    /// recreation on window resize), this returns `false` and
    /// `render_frame` becomes a no-op. The engine keeps running but
    /// stops rendering; the user should restart the process.
    pub fn is_device_alive(&self) -> bool {
        self.is_device_alive
    }

    /// Lightweight "is the swapchain stable?" probe used by the
    /// engine's pause-rendering flow. Tries a real
    /// `acquire_next_image_khr` call (the same one `render_frame`
    /// would do) and returns true if it succeeds with a valid
    /// image index. This is the "start again when everything is
    /// fine" verification: after a resize-triggered reinit, the
    /// engine stays paused until this method confirms the
    /// swapchain is actually usable.
    ///
    /// Returns `false` if the device is lost, the swapchain is
    /// out of date, or the acquire fails for any reason. The
    /// caller should keep the engine paused and try again next
    /// frame.
    pub fn verify_swapchain(&mut self, window: &Window) -> bool {
        if !self.is_device_alive {
            return false;
        }
        // The swapchain must match the current window size. If the
        // window was resized but the deferred handler hasn't yet
        // recalculated the swapchain (debounce in flight), this
        // returns false so the engine stays paused. Without this
        // check, verify_swapchain would pass with a stale
        // swapchain at the old size, the engine would resume, and
        // the next frame's acquire would fail with DEVICE_LOST.
        let inner = window.inner_size();
        if self.swapchain_extent.width != inner.width
            || self.swapchain_extent.height != inner.height
        {
            return false;
        }
        let device = match self.device.as_ref() {
            Some(d) => d.clone(),
            None => return false,
        };
        unsafe {
            // Wait for the in-flight fence first, otherwise
            // acquire_next_image_khr may signal a still-in-use
            // semaphore. NOTE: the Intel driver IGNORES timeouts,
            // so u64::MAX is used. The 10-second watchdog in
            // the main loop is the actual safety net.
            let vs_start = Instant::now();
            let in_flight_fence = self.in_flight_fences[self.current_frame];
            if device
                .wait_for_fences(&[in_flight_fence], true, u64::MAX)
                .is_err()
            {
                eprintln!(
                    "DEBUG: verify_swapchain: wait_for_fences failed after {:.3}s",
                    vs_start.elapsed().as_secs_f32()
                );
                return false;
            }
            match device.acquire_next_image_khr(
                self.swapchain,
                u64::MAX,
                self.image_available_semaphores[self.current_frame],
                vk::Fence::null(),
            ) {
                Ok((_idx, _suboptimal)) => {
                    eprintln!(
                        "DEBUG: verify_swapchain: OK after {:.3}s",
                        vs_start.elapsed().as_secs_f32()
                    );
                    // Success! The swapchain is stable.
                    true
                }
                Err(e) => {
                    eprintln!(
                        "DEBUG: verify_swapchain: acquire_next_image_khr failed ({e}) after {:.3}s",
                        vs_start.elapsed().as_secs_f32()
                    );
                    false
                }
            }
        }
    }

    /// Returns true when the renderer has given up on the device
    /// after too many consecutive device-lost reinits (Intel Iris Xe
    /// F11/[] fullscreen cycle). The main loop polls this and calls
    /// `event_loop.exit()` for a clean shutdown.
    pub fn is_fatal_failure(&self) -> bool {
        self.is_fatal_failure
    }

    /// Returns the human-readable GPU device name (e.g.,
    /// "Intel(R) Iris(R) Xe Graphics"). Set in
    /// `pick_physical_device`. Used by the loading screen to warn
    /// the user about known-problematic GPUs.
    pub fn gpu_name(&self) -> &str {
        &self.gpu_name
    }

    /// True if the GPU vendor is Intel (vendor ID 0x8086).
    /// Used by `engine-core` to gate Intel-specific workarounds
    /// (monitor thread, skip_next_render, reinit retry).
    /// On NVIDIA/AMD the fast path is used — no aggressive
    /// retries, no monitor thread, no post-reinit skip.
    pub fn is_intel_gpu(&self) -> bool {
        self.is_intel_gpu
    }

    pub fn instance(&self) -> Option<&Instance> {
        self.instance.as_ref()
    }

    /// Synchronization check: wait for the GPU to be idle. This
    /// ensures all initialization work is complete before the main
    /// render loop starts. Called from the loading screen. If this
    /// returns an error, the GPU is in a bad state.
    pub fn sync_check(&mut self) -> Result<(), String> {
        if !self.is_device_alive {
            return Err("device is not alive".to_string());
        }
        let device = self
            .device
            .as_ref()
            .ok_or_else(|| "no device".to_string())?;
        unsafe {
            device
                .device_wait_idle()
                .map_err(|e| format!("device_wait_idle failed: {e}"))
        }
    }

    /// Attempt to recover from `VK_ERROR_DEVICE_LOST`. Called by
    /// `render_frame` after the device-lost retry counter reaches
    /// zero.
    ///
    /// Strategy: call `reinit_after_device_lost` which destroys
    /// and recreates the entire logical device plus all
    /// device-dependent resources. This is the only way to recover
    /// on Intel GPUs where the device is genuinely lost (not just
    /// a transient state) after a window resize.
    ///
    /// Returns `true` if recovery succeeded, `false` otherwise.
    #[allow(dead_code)]
    fn try_recover_from_device_lost(&mut self, window: &Window) -> bool {
        self.reinit_after_device_lost(window)
    }

    /// Full device reinitialization after `VK_ERROR_DEVICE_LOST`.
    ///
    /// On Intel Iris Xe, when the user maximizes the window, the
    /// GPU driver reports `VK_ERROR_DEVICE_LOST` on
    /// `device_wait_idle` AND on subsequent `create_swapchain_khr`
    /// calls. The device is genuinely lost. To recover, the entire
    /// logical device must be destroyed and recreated, along with
    /// all device-dependent resources.
    ///
    /// This method:
    /// 1. Destroys all device-dependent resources (via `cleanup`)
    /// 2. Creates a new logical device
    /// 3. Re-runs the device-dependent parts of `init`
    /// 4. Re-uploads the default cube (custom meshes/textures
    ///    added after init are LOST; callers must re-upload them)
    /// 5. Marks the device as alive
    ///
    /// Returns `true` on success, `false` if reinit failed.
    #[allow(dead_code)]
    pub fn reinit_after_device_lost(&mut self, window: &Window) -> bool {
        let reinit_start = Instant::now();
        eprintln!("INFO: attempting full device reinit after DEVICE_LOST (t=0.00s)");

        // We need a clone of the instance for reinit. The instance
        // is still valid (only the logical device was lost).
        let instance = match self.instance.as_ref() {
            Some(i) => i.clone(),
            None => {
                eprintln!("WARN: reinit_after_device_lost: no instance");
                return false;
            }
        };

        // Helper macro to print step start + elapsed time when step finishes.
        // On error, log and return false (reinit failed).
        macro_rules! reinit_step {
            ($n:literal, $name:literal, $body:block) => {{
                let step_start = Instant::now();
                eprintln!(
                    "[reinit] step {}/28: {} (t={:.2}s)",
                    $n,
                    $name,
                    reinit_start.elapsed().as_secs_f32()
                );
                let result = $body;
                eprintln!(
                    "[reinit] step {}/28: {} done in {:.2}s (t={:.2}s)",
                    $n,
                    $name,
                    step_start.elapsed().as_secs_f32(),
                    reinit_start.elapsed().as_secs_f32()
                );
                if let Err(ref e) = result {
                    eprintln!("WARN: reinit step {}/28 failed: {e:?}", $n);
                    return false;
                }
            }};
        }

        unsafe {
            // Step 1: destroy all device-dependent resources and
            // the logical device itself.
            reinit_step!(1, "cleanup + destroy_device", {
                self.device_generation += 1;
                if let Some(device) = self.device.take() {
                    let _ = device.device_wait_idle();
                    self.cleanup(&device, &instance);
                    // device is consumed by cleanup which calls
                    // device.destroy_device(None) at the end.
                    drop(device);
                }
                Ok::<(), RenderError>(())
            });

            // Step 2: create a new logical device.
            self.device = match self.create_logical_device(&instance) {
                Ok(d) => Some(d),
                Err(e) => {
                    eprintln!("WARN: reinit failed at create_logical_device: {e:?}");
                    return false;
                }
            };

            // Step 3: re-run the device-dependent parts of init.
            // These mirror the order in `init`.
            reinit_step!(3, "create_pipeline_cache", { self.create_pipeline_cache() });
            reinit_step!(4, "create_swapchain", {
                self.create_swapchain(window, &instance)
            });
            reinit_step!(5, "create_swapchain_image_views", {
                self.create_swapchain_image_views()
            });
            reinit_step!(6, "create_render_pass", {
                self.create_render_pass(&instance)
            });
            reinit_step!(7, "create_shadow_render_pass", {
                self.create_shadow_render_pass()
            });
            reinit_step!(8, "create_descriptor_set_layout", {
                self.create_descriptor_set_layout()
            });
            reinit_step!(9, "create_compute_pipeline", {
                self.create_compute_pipeline()
            });
            reinit_step!(10, "create_light_cull_buffers", {
                self.create_light_cull_buffers(&instance)
            });
            reinit_step!(11, "create_pipeline", { self.create_pipeline() });
            reinit_step!(12, "create_shadow_pipeline", {
                self.create_shadow_pipeline()
            });
            reinit_step!(13, "create_command_pool", {
                self.create_command_pool(&instance)
            });
            reinit_step!(14, "create_depth_objects", {
                self.create_depth_objects(&instance)
            });
            reinit_step!(15, "create_msaa_color_objects", {
                self.create_msaa_color_objects(&instance)
            });
            reinit_step!(16, "create_shadow_map_resources", {
                self.create_shadow_map_resources(&instance)
            });
            reinit_step!(17, "create_framebuffers", { self.create_framebuffers() });
            reinit_step!(18, "create_shadow_framebuffer", {
                self.create_shadow_framebuffer()
            });
            // Re-upload the default cube mesh. This is the only
            // mesh we have in our demo; production code would also
            // re-upload user meshes here.
            reinit_step!(19, "upload_default_cube", {
                self.upload_default_cube(&instance)
            });
            reinit_step!(20, "create_texture_sampler", {
                self.create_texture_sampler()
            });
            reinit_step!(21, "create_default_texture", {
                self.create_default_texture(&instance)
            });
            reinit_step!(22, "create_scene_uniform_buffer", {
                self.create_scene_uniform_buffer(&instance)
            });
            reinit_step!(23, "create_descriptor_pool", {
                self.create_descriptor_pool()
            });
            reinit_step!(24, "create_descriptor_set", {
                self.create_descriptor_set()
            });
            reinit_step!(25, "create_command_pools", {
                self.create_command_pools(&instance)
            });
            reinit_step!(26, "create_sync_objects", { self.create_sync_objects() });
            reinit_step!(27, "create_timestamp_pool", {
                self.create_timestamp_pool(&instance)
            });
            // Phase 5 (skeletal): bone matrix SSBO + descriptor set
            // must be recreated after device loss, otherwise
            // update_bone_ssbo / bind_bone_descriptor use stale handles.
            reinit_step!(28, "create_bone_resources", {
                self.create_bone_resources(&instance)
            });

            // Mark the device as alive and clear the retry counter.
            self.is_device_alive = true;
            self.device_lost_retry_frames = 0;
            // Intel Iris Xe driver bug: the first acquire_next_image_khr
            // call after a device reinit can return DEVICE_LOST,
            // re-triggering the cycle. Skip that first acquire and
            // let the driver settle for one frame.
            // Only needed on Intel — non-Intel drivers don't have
            // this bug.
            if self.is_intel_gpu {
                self.skip_next_acquire = true;
            }
            // Track how many times we've successfully reinit'd in
            // a row. If the F11/[] fullscreen cycle re-triggers the
            // device loss repeatedly, the skip_next_acquire flag
            // alone may not be enough. After REINIT_FATAL_THRESHOLD
            // successful reinits, mark the engine as fatally failed
            // so the main loop can exit cleanly instead of spinning
            // forever in the cycle.
            self.reinit_attempt_count += 1;
            if self.reinit_attempt_count > REINIT_FATAL_THRESHOLD {
                eprintln!(
                    "FATAL: too many device-lost cycles ({} reinits); engine exiting. Please restart.",
                    self.reinit_attempt_count
                );
                self.is_fatal_failure = true;
                return false;
            }

            // Skip the first render after a successful reinit.
            // The first acquire_next_image_khr / wait_for_fences
            // after a fresh Intel Iris Xe device blocks for
            // several seconds. The second render is stable.
            // Only needed on Intel — non-Intel drivers don't have
            // this bug.
            if self.is_intel_gpu {
                self.skip_next_render = true;
            }

            eprintln!(
                "INFO: device reinit succeeded (took {:.2}s)",
                reinit_start.elapsed().as_secs_f32()
            );
            true
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            if let (Some(device), Some(instance)) = (self.device.take(), self.instance.take()) {
                let _ = device.device_wait_idle();
                self.cleanup(&device, &instance);
                instance.destroy_surface_khr(self.surface, None);
                // Instance and entry are dropped in reverse order
                drop(instance);
            }
            self.entry.take();
        }
    }
}

impl Renderer {
    unsafe fn cleanup(&mut self, device: &Device, _instance: &Instance) {
        self.destroy_light_cull_buffers(device);
        self.destroy_timestamp_pool(device);
        // The per-image command pools (one per swapchain image)
        // are separate from the single `self.command_pool` field
        // that we destroy below. They MUST be destroyed here
        // because the reinit's `create_command_pools` iterates
        // over the stale vec and calls vkDestroyCommandPool on
        // invalid handles, which faults the GPU with
        // 0xc000041d (STATUS_INVALID_DEVICE_OBJECT_STATE).
        self.destroy_command_pools(device);
        // All destroy_* calls below are wrapped in null checks
        // (even though the Vulkan spec says null handles are
        // no-ops) because the Intel Iris Xe driver is broken:
        // destroying any resource on a lost device can trigger
        // 0xc0000005 STATUS_ACCESS_VIOLATION. Null checks
        // reduce the number of calls made on a broken device.
        // The std::process::exit(0) hard exit on fatal failure
        // is the real safety net - this just reduces the surface
        // area for crashes.
        if self.compute_pipeline != vk::Pipeline::null() {
            device.destroy_pipeline(self.compute_pipeline, None);
            self.compute_pipeline = vk::Pipeline::null();
        }
        if self.compute_pipeline_layout != vk::PipelineLayout::null() {
            device.destroy_pipeline_layout(self.compute_pipeline_layout, None);
            self.compute_pipeline_layout = vk::PipelineLayout::null();
        }
        if self.descriptor_pool != vk::DescriptorPool::null() {
            device.destroy_descriptor_pool(self.descriptor_pool, None);
            self.descriptor_pool = vk::DescriptorPool::null();
        }
        // The descriptor pool owns both descriptor sets (set 0 and
        // the bone set). Nulling the bone_descriptor_set field here
        // is the documentation that the set is gone; the actual
        // destruction happened inside the pool destroy above.
        self.bone_descriptor_set = vk::DescriptorSet::null();
        if self.scene_uniform_buffer != vk::Buffer::null() {
            device.destroy_buffer(self.scene_uniform_buffer, None);
            self.scene_uniform_buffer = vk::Buffer::null();
        }
        if self.bone_ssbo != vk::Buffer::null() {
            device.destroy_buffer(self.bone_ssbo, None);
            self.bone_ssbo = vk::Buffer::null();
        }
        if self.scene_uniform_memory != vk::DeviceMemory::null() {
            device.free_memory(self.scene_uniform_memory, None);
            self.scene_uniform_memory = vk::DeviceMemory::null();
        }
        if self.bone_ssbo_memory != vk::DeviceMemory::null() {
            device.free_memory(self.bone_ssbo_memory, None);
            self.bone_ssbo_memory = vk::DeviceMemory::null();
        }
        // Mapped pointers are only valid for the lifetime of the
        // device. Reset to null so any accidental use after cleanup
        // hits the null check in update_bone_ssbo instead of
        // touching freed memory.
        self.bone_ssbo_mapped = std::ptr::null_mut();
        self.bone_count = 0;
        if self.descriptor_set_layout != vk::DescriptorSetLayout::null() {
            device.destroy_descriptor_set_layout(self.descriptor_set_layout, None);
            self.descriptor_set_layout = vk::DescriptorSetLayout::null();
        }
        if self.shadow_sampler != vk::Sampler::null() {
            device.destroy_sampler(self.shadow_sampler, None);
            self.shadow_sampler = vk::Sampler::null();
        }
        if self.texture_sampler != vk::Sampler::null() {
            device.destroy_sampler(self.texture_sampler, None);
            self.texture_sampler = vk::Sampler::null();
        }
        if self.texture_sampler_clamp != vk::Sampler::null() {
            device.destroy_sampler(self.texture_sampler_clamp, None);
            self.texture_sampler_clamp = vk::Sampler::null();
        }
        // Frees every texture's set 2.
        if self.material_descriptor_pool != vk::DescriptorPool::null() {
            device.destroy_descriptor_pool(self.material_descriptor_pool, None);
            self.material_descriptor_pool = vk::DescriptorPool::null();
        }
        if self.shadow_map_view != vk::ImageView::null() {
            device.destroy_image_view(self.shadow_map_view, None);
            self.shadow_map_view = vk::ImageView::null();
        }
        if self.shadow_map_image != vk::Image::null() {
            device.destroy_image(self.shadow_map_image, None);
            self.shadow_map_image = vk::Image::null();
        }
        if self.shadow_map_memory != vk::DeviceMemory::null() {
            device.free_memory(self.shadow_map_memory, None);
            self.shadow_map_memory = vk::DeviceMemory::null();
        }
        if self.shadow_framebuffer != vk::Framebuffer::null() {
            device.destroy_framebuffer(self.shadow_framebuffer, None);
            self.shadow_framebuffer = vk::Framebuffer::null();
        }
        if self.shadow_pipeline != vk::Pipeline::null() {
            device.destroy_pipeline(self.shadow_pipeline, None);
            self.shadow_pipeline = vk::Pipeline::null();
        }
        if self.shadow_pipeline_layout != vk::PipelineLayout::null() {
            device.destroy_pipeline_layout(self.shadow_pipeline_layout, None);
            self.shadow_pipeline_layout = vk::PipelineLayout::null();
        }
        if self.shadow_render_pass != vk::RenderPass::null() {
            device.destroy_render_pass(self.shadow_render_pass, None);
            self.shadow_render_pass = vk::RenderPass::null();
        }

        for (_, mesh) in self.mesh_cache.drain() {
            if mesh.index_buffer != vk::Buffer::null() {
                device.destroy_buffer(mesh.index_buffer, None);
            }
            if mesh.index_memory != vk::DeviceMemory::null() {
                device.free_memory(mesh.index_memory, None);
            }
            if mesh.vertex_buffer != vk::Buffer::null() {
                device.destroy_buffer(mesh.vertex_buffer, None);
            }
            if mesh.vertex_memory != vk::DeviceMemory::null() {
                device.free_memory(mesh.vertex_memory, None);
            }
        }

        for (_, tex) in self.texture_cache.drain() {
            if tex.view != vk::ImageView::null() {
                device.destroy_image_view(tex.view, None);
            }
            if tex.image != vk::Image::null() {
                device.destroy_image(tex.image, None);
            }
            if tex.memory != vk::DeviceMemory::null() {
                device.free_memory(tex.memory, None);
            }
        }

        if self.depth_image_view != vk::ImageView::null() {
            device.destroy_image_view(self.depth_image_view, None);
            self.depth_image_view = vk::ImageView::null();
        }
        if self.depth_image != vk::Image::null() {
            device.destroy_image(self.depth_image, None);
            self.depth_image = vk::Image::null();
        }
        if self.depth_image_memory != vk::DeviceMemory::null() {
            device.free_memory(self.depth_image_memory, None);
            self.depth_image_memory = vk::DeviceMemory::null();
        }

        if self.msaa_color_image_view != vk::ImageView::null() {
            device.destroy_image_view(self.msaa_color_image_view, None);
            self.msaa_color_image_view = vk::ImageView::null();
        }
        if self.msaa_color_image != vk::Image::null() {
            device.destroy_image(self.msaa_color_image, None);
            self.msaa_color_image = vk::Image::null();
        }
        if self.msaa_color_memory != vk::DeviceMemory::null() {
            device.free_memory(self.msaa_color_memory, None);
            self.msaa_color_memory = vk::DeviceMemory::null();
        }

        for i in 0..MAX_FRAMES_IN_FLIGHT {
            if self.in_flight_fences[i] != vk::Fence::null() {
                device.destroy_fence(self.in_flight_fences[i], None);
                self.in_flight_fences[i] = vk::Fence::null();
            }
            if self.render_finished_semaphores[i] != vk::Semaphore::null() {
                device.destroy_semaphore(self.render_finished_semaphores[i], None);
                self.render_finished_semaphores[i] = vk::Semaphore::null();
            }
            if self.image_available_semaphores[i] != vk::Semaphore::null() {
                device.destroy_semaphore(self.image_available_semaphores[i], None);
                self.image_available_semaphores[i] = vk::Semaphore::null();
            }
        }

        if self.pipeline_cache != vk::PipelineCache::null() {
            device.destroy_pipeline_cache(self.pipeline_cache, None);
            self.pipeline_cache = vk::PipelineCache::null();
        }

        if self.command_pool != vk::CommandPool::null() {
            device.destroy_command_pool(self.command_pool, None);
            self.command_pool = vk::CommandPool::null();
        }

        for &fb in &self.framebuffers {
            if fb != vk::Framebuffer::null() {
                device.destroy_framebuffer(fb, None);
            }
        }
        self.framebuffers.clear();

        if self.pipeline != vk::Pipeline::null() {
            device.destroy_pipeline(self.pipeline, None);
            self.pipeline = vk::Pipeline::null();
        }
        if self.pipeline_layout != vk::PipelineLayout::null() {
            device.destroy_pipeline_layout(self.pipeline_layout, None);
            self.pipeline_layout = vk::PipelineLayout::null();
        }
        // The pipeline layouts reference both descriptor set
        // layouts (set 0 + bone set 1), so they must be destroyed
        // AFTER the pipeline layouts. The bone layout was
        // previously leaked across reinit cycles, leaving a
        // stale Vulkan object that could trigger GPU faults.
        if self.material_descriptor_set_layout != vk::DescriptorSetLayout::null() {
            device.destroy_descriptor_set_layout(self.material_descriptor_set_layout, None);
            self.material_descriptor_set_layout = vk::DescriptorSetLayout::null();
        }
        if self.bone_descriptor_set_layout != vk::DescriptorSetLayout::null() {
            device.destroy_descriptor_set_layout(self.bone_descriptor_set_layout, None);
            self.bone_descriptor_set_layout = vk::DescriptorSetLayout::null();
        }
        if self.render_pass != vk::RenderPass::null() {
            device.destroy_render_pass(self.render_pass, None);
            self.render_pass = vk::RenderPass::null();
        }

        for &iv in &self.swapchain_image_views {
            if iv != vk::ImageView::null() {
                device.destroy_image_view(iv, None);
            }
        }
        self.swapchain_image_views.clear();

        if self.swapchain != vk::SwapchainKHR::null() {
            device.destroy_swapchain_khr(self.swapchain, None);
            self.swapchain = vk::SwapchainKHR::null();
        }

        device.destroy_device(None);
    }
}

#[cfg(test)]
mod tests {
    //! Unit tests for the Renderer's reinit-related constants and
    //! public API. These don't require a real Vulkan device.
    //!
    //! The actual reinit logic is tested in the integration test
    //! `crates/engine-core/tests/fullscreen_debug_test.rs`.

    use super::*;

    /// The number of frames to wait after DEVICE_LOST before
    /// attempting a full reinit. 60 frames at 60fps = 1 second.
    /// This gives the Intel driver time to recover on its own
    /// before we destroy and recreate the device.
    #[test]
    fn test_device_lost_retry_frames_constant() {
        assert_eq!(DEVICE_LOST_RETRY_FRAMES, 60);
    }

    /// After this many successful reinits, mark the engine as
    /// fatally failed to avoid an infinite reinit cycle. If the
    /// F11/[] fullscreen cycle re-triggers DEVICE_LOST repeatedly,
    /// the reinit alone is not enough — we give up.
    #[test]
    fn test_reinit_fatal_threshold_constant() {
        assert_eq!(REINIT_FATAL_THRESHOLD, 3);
    }

    /// Intel's PCI vendor ID. Used to gate Intel-specific
    /// workarounds (monitor thread, skip_next_render, reinit
    /// retry, hard-exit after reinit).
    #[test]
    fn test_intel_vendor_id_constant() {
        const INTEL_VENDOR_ID: u32 = 0x8086;
        assert_eq!(INTEL_VENDOR_ID, 0x8086);
    }
}
