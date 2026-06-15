#![allow(unsafe_op_in_unsafe_fn)]

use std::collections::HashSet;
use std::ffi::CStr;
use std::mem::size_of;

use cgmath::Matrix4;
use vulkanalia::loader::{LibloadingLoader, LIBRARY};
use vulkanalia::prelude::v1_0::*;
use vulkanalia::window as vk_window;
use vulkanalia::vk::{self, KhrSurfaceExtensionInstanceCommands, KhrSwapchainExtensionDeviceCommands};
use winit::window::Window;

use crate::error::RenderError;
use crate::mesh::Vertex;

include!(concat!(env!("OUT_DIR"), "/triangle_vert.rs"));
include!(concat!(env!("OUT_DIR"), "/triangle_frag.rs"));

const VALIDATION_ENABLED: bool = cfg!(debug_assertions);
const VALIDATION_LAYER: vk::ExtensionName =
    vk::ExtensionName::from_bytes(b"VK_LAYER_KHRONOS_validation");
const DEVICE_EXTENSIONS: &[vk::ExtensionName] = &[vk::KHR_SWAPCHAIN_EXTENSION.name];

const CUBE_VERTICES: &[Vertex] = &[
    Vertex::new([-0.5, -0.5,  0.5], [0.0, 0.0, 1.0], [0.0, 1.0]),
    Vertex::new([ 0.5, -0.5,  0.5], [0.0, 0.0, 1.0], [1.0, 1.0]),
    Vertex::new([ 0.5,  0.5,  0.5], [0.0, 0.0, 1.0], [1.0, 0.0]),
    Vertex::new([-0.5,  0.5,  0.5], [0.0, 0.0, 1.0], [0.0, 0.0]),
    Vertex::new([ 0.5, -0.5, -0.5], [0.0, 0.0, 1.0], [0.0, 1.0]),
    Vertex::new([-0.5, -0.5, -0.5], [0.0, 0.0, 1.0], [1.0, 1.0]),
    Vertex::new([-0.5,  0.5, -0.5], [0.0, 0.0, 1.0], [1.0, 0.0]),
    Vertex::new([ 0.5,  0.5, -0.5], [0.0, 0.0, 1.0], [0.0, 0.0]),
    Vertex::new([-0.5,  0.5,  0.5], [0.0, 0.0, 1.0], [0.0, 1.0]),
    Vertex::new([ 0.5,  0.5,  0.5], [0.0, 0.0, 1.0], [1.0, 1.0]),
    Vertex::new([ 0.5,  0.5, -0.5], [0.0, 0.0, 1.0], [1.0, 0.0]),
    Vertex::new([-0.5,  0.5, -0.5], [0.0, 0.0, 1.0], [0.0, 0.0]),
    Vertex::new([-0.5, -0.5, -0.5], [0.0, 0.0, 1.0], [0.0, 1.0]),
    Vertex::new([ 0.5, -0.5, -0.5], [0.0, 0.0, 1.0], [1.0, 1.0]),
    Vertex::new([ 0.5, -0.5,  0.5], [0.0, 0.0, 1.0], [1.0, 0.0]),
    Vertex::new([-0.5, -0.5,  0.5], [0.0, 0.0, 1.0], [0.0, 0.0]),
    Vertex::new([ 0.5, -0.5,  0.5], [0.0, 0.0, 1.0], [0.0, 1.0]),
    Vertex::new([ 0.5, -0.5, -0.5], [0.0, 0.0, 1.0], [1.0, 1.0]),
    Vertex::new([ 0.5,  0.5, -0.5], [0.0, 0.0, 1.0], [1.0, 0.0]),
    Vertex::new([ 0.5,  0.5,  0.5], [0.0, 0.0, 1.0], [0.0, 0.0]),
    Vertex::new([-0.5, -0.5, -0.5], [0.0, 0.0, 1.0], [0.0, 1.0]),
    Vertex::new([-0.5, -0.5,  0.5], [0.0, 0.0, 1.0], [1.0, 1.0]),
    Vertex::new([-0.5,  0.5,  0.5], [0.0, 0.0, 1.0], [1.0, 0.0]),
    Vertex::new([-0.5,  0.5, -0.5], [0.0, 0.0, 1.0], [0.0, 0.0]),
];

const CUBE_INDICES: &[u16] = &[
    0, 1, 2, 2, 3, 0, 4, 5, 6, 6, 7, 4,
    8, 9, 10, 10, 11, 8, 12, 13, 14, 14, 15, 12,
    16, 17, 18, 18, 19, 16, 20, 21, 22, 22, 23, 20,
];

#[repr(C)]
#[derive(Copy, Clone, Debug)]
struct UniformBufferObject {
    model: Matrix4<f32>,
    view: Matrix4<f32>,
    proj: Matrix4<f32>,
}

#[derive(Debug, Clone)]
pub struct RenderConfig {
    pub window_size: (u32, u32),
    pub vsync: bool,
    pub target_fps: u32,
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self { window_size: (800, 600), vsync: true, target_fps: 60 }
    }
}

pub struct Renderable {
    pub mesh: crate::mesh::MeshHandle,
    pub material: u64,
    pub transform: [[f32; 4]; 4],
}

pub struct Scene {
    pub renderables: Vec<Renderable>,
    pub ambient_light: [f32; 3],
}

impl Default for Scene {
    fn default() -> Self {
        Self { renderables: Vec::new(), ambient_light: [0.1, 0.1, 0.15] }
    }
}

pub struct FrameResult {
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
    image_available: vk::Semaphore,
    render_finished: vk::Semaphore,
    in_flight_fence: vk::Fence,
    depth_format: vk::Format,
    depth_image: vk::Image,
    depth_image_memory: vk::DeviceMemory,
    depth_image_view: vk::ImageView,
    vertex_buffer: vk::Buffer,
    vertex_buffer_memory: vk::DeviceMemory,
    index_buffer: vk::Buffer,
    index_buffer_memory: vk::DeviceMemory,
    uniform_buffer: vk::Buffer,
    uniform_buffer_memory: vk::DeviceMemory,
    uniform_buffer_mapped: *mut u8,
    texture_image: vk::Image,
    texture_image_memory: vk::DeviceMemory,
    texture_image_view: vk::ImageView,
    texture_sampler: vk::Sampler,
    descriptor_set_layout: vk::DescriptorSetLayout,
    descriptor_pool: vk::DescriptorPool,
    descriptor_sets: Vec<vk::DescriptorSet>,
    next_mesh_id: u64,
}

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
            pipeline_layout: vk::PipelineLayout::null(),
            pipeline: vk::Pipeline::null(),
            framebuffers: Vec::new(),
            command_pool: vk::CommandPool::null(),
            command_buffers: Vec::new(),
            image_available: vk::Semaphore::null(),
            render_finished: vk::Semaphore::null(),
            in_flight_fence: vk::Fence::null(),
            depth_format: vk::Format::UNDEFINED,
            depth_image: vk::Image::null(),
            depth_image_memory: vk::DeviceMemory::null(),
            depth_image_view: vk::ImageView::null(),
            vertex_buffer: vk::Buffer::null(),
            vertex_buffer_memory: vk::DeviceMemory::null(),
            index_buffer: vk::Buffer::null(),
            index_buffer_memory: vk::DeviceMemory::null(),
            uniform_buffer: vk::Buffer::null(),
            uniform_buffer_memory: vk::DeviceMemory::null(),
            uniform_buffer_mapped: std::ptr::null_mut(),
            texture_image: vk::Image::null(),
            texture_image_memory: vk::DeviceMemory::null(),
            texture_image_view: vk::ImageView::null(),
            texture_sampler: vk::Sampler::null(),
            descriptor_set_layout: vk::DescriptorSetLayout::null(),
            descriptor_pool: vk::DescriptorPool::null(),
            descriptor_sets: Vec::new(),
            next_mesh_id: 1,
        };

        unsafe { r.init(window, &config)? };
        Ok(r)
    }

    unsafe fn init(&mut self, window: &Window, _config: &RenderConfig) -> Result<(), RenderError> {
        let instance = self.instance.take().unwrap();

        self.pick_physical_device(&instance)?;
        let device = self.create_logical_device(&instance)?;
        self.device = Some(device);

        self.create_swapchain(window, &instance)?;
        self.create_swapchain_image_views()?;
        self.create_render_pass(&instance)?;
        self.create_descriptor_set_layout()?;
        self.create_pipeline()?;
        self.create_command_pool(&instance)?;
        self.create_depth_objects(&instance)?;
        self.create_framebuffers()?;
        self.create_vertex_buffer(&instance)?;
        self.create_index_buffer(&instance)?;
        self.create_uniform_buffer(&instance)?;
        self.create_texture_image(&instance)?;
        self.create_texture_image_view()?;
        self.create_texture_sampler()?;
        self.create_descriptor_pool()?;
        self.create_descriptor_sets()?;
        self.create_command_buffers()?;
        self.create_sync_objects()?;

        self.instance = Some(instance);
        Ok(())
    }

    pub fn recreate_swapchain(&mut self, window: &Window) -> Result<(), RenderError> {
        let device = self.device.take().unwrap();
        let instance = self.instance.take().unwrap();
        unsafe {
            device.device_wait_idle().unwrap();
            self.destroy_swapchain_objects();
            self.create_swapchain(window, &instance)?;
            self.create_swapchain_image_views()?;
            self.create_depth_objects(&instance)?;
            self.create_framebuffers()?;
            self.create_command_buffers()?;
        }
        self.device = Some(device);
        self.instance = Some(instance);
        Ok(())
    }

    pub fn render_frame(&mut self, model: &Matrix4<f32>, view: &Matrix4<f32>, proj: &Matrix4<f32>) -> FrameResult {
        unsafe { self.update_uniform_buffer(model, view, proj); }

        let device = match self.device.as_ref() {
            Some(d) => d,
            None => return FrameResult { triangles_drawn: 0, draw_calls: 0 },
        };
        unsafe {
            device.wait_for_fences(&[self.in_flight_fence], true, u64::MAX).unwrap();
            device.reset_fences(&[self.in_flight_fence]).unwrap();

            let image_index = match device.acquire_next_image_khr(
                self.swapchain,
                u64::MAX,
                self.image_available,
                vk::Fence::null(),
            ) {
                Ok((idx, _)) => idx as usize,
                Err(vk::ErrorCode::OUT_OF_DATE_KHR) => return FrameResult { triangles_drawn: 0, draw_calls: 0 },
                Err(e) => panic!("Failed to acquire swapchain image: {e}"),
            };

            self.update_uniform_buffer(model, view, proj);

            device.reset_command_pool(self.command_pool, vk::CommandPoolResetFlags::empty()).unwrap();

            let command_buffer = self.command_buffers[image_index];
            let info = vk::CommandBufferBeginInfo::builder();
            device.begin_command_buffer(command_buffer, &info).unwrap();

            let render_area = vk::Rect2D::builder()
                .offset(vk::Offset2D::default())
                .extent(self.swapchain_extent);

            let color_clear = vk::ClearValue {
                color: vk::ClearColorValue { float32: [0.1, 0.2, 0.3, 1.0] },
            };
            let depth_clear = vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 },
            };
            let clear_values = &[color_clear, depth_clear];

            let render_pass_info = vk::RenderPassBeginInfo::builder()
                .render_pass(self.render_pass)
                .framebuffer(self.framebuffers[image_index])
                .render_area(render_area)
                .clear_values(clear_values);

            device.cmd_begin_render_pass(command_buffer, &render_pass_info, vk::SubpassContents::INLINE);
            device.cmd_bind_pipeline(command_buffer, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            device.cmd_bind_vertex_buffers(command_buffer, 0, &[self.vertex_buffer], &[0]);
            device.cmd_bind_index_buffer(command_buffer, self.index_buffer, 0, vk::IndexType::UINT16);
            device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline_layout,
                0,
                &self.descriptor_sets,
                &[],
            );
            device.cmd_draw_indexed(command_buffer, CUBE_INDICES.len() as u32, 1, 0, 0, 0);
            device.cmd_end_render_pass(command_buffer);
            device.end_command_buffer(command_buffer).unwrap();

            let wait_semaphores = &[self.image_available];
            let wait_stages = &[vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
            let signal_semaphores = &[self.render_finished];
            let cmd_bufs = [command_buffer];
            let submit_info = vk::SubmitInfo::builder()
                .wait_semaphores(wait_semaphores)
                .wait_dst_stage_mask(wait_stages)
                .command_buffers(&cmd_bufs)
                .signal_semaphores(signal_semaphores);

            device.queue_submit(self.graphics_queue, &[submit_info], self.in_flight_fence).unwrap();

            let swapchains = [self.swapchain];
            let image_indices = [image_index as u32];
            let present_info = vk::PresentInfoKHR::builder()
                .wait_semaphores(signal_semaphores)
                .swapchains(&swapchains)
                .image_indices(&image_indices);

            if let Err(vk::ErrorCode::OUT_OF_DATE_KHR) =
                device.queue_present_khr(self.present_queue, &present_info)
            {
            }
        }

        FrameResult { triangles_drawn: (CUBE_INDICES.len() / 3) as u32, draw_calls: 1 }
    }

    pub fn next_mesh_handle(&self) -> u64 {
        // This is a placeholder; real mesh allocation will come later.
        self.next_mesh_id
    }

    unsafe fn update_uniform_buffer(&self, model: &Matrix4<f32>, view: &Matrix4<f32>, proj: &Matrix4<f32>) {
        let correction = Matrix4::new(
            1.0, 0.0, 0.0, 0.0,
            0.0, -1.0, 0.0, 0.0,
            0.0, 0.0, 0.5, 0.0,
            0.0, 0.0, 0.5, 1.0,
        );

        let ubo = UniformBufferObject {
            model: *model,
            view: *view,
            proj: correction * proj,
        };

        std::ptr::copy_nonoverlapping(
            &ubo as *const UniformBufferObject as *const u8,
            self.uniform_buffer_mapped,
            size_of::<UniformBufferObject>(),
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
                .unwrap_or("unknown");
            eprintln!("Found GPU: {name}");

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
        let families = unsafe { instance.get_physical_device_queue_family_properties(physical_device) };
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

        let layers = if VALIDATION_ENABLED {
            vec![VALIDATION_LAYER.as_ptr()]
        } else {
            vec![]
        };

        let extensions = DEVICE_EXTENSIONS.iter().map(|n| n.as_ptr()).collect::<Vec<_>>();
        let features = vk::PhysicalDeviceFeatures::builder().sampler_anisotropy(true);

        let info = vk::DeviceCreateInfo::builder()
            .queue_create_infos(&queue_infos)
            .enabled_layer_names(&layers)
            .enabled_extension_names(&extensions)
            .enabled_features(&features);

        let device = instance
            .create_device(self.physical_device, &info, None)
            .map_err(|e| RenderError::InitFailed(format!("Failed to create logical device: {e}")))?;

        self.graphics_queue = device.get_device_queue(indices.0, 0);
        self.present_queue = device.get_device_queue(indices.1, 0);
        Ok(device)
    }

    // ---- Swapchain ----

    unsafe fn create_swapchain(&mut self, window: &Window, instance: &Instance) -> Result<(), RenderError> {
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
            .find(|f| f.format == vk::Format::B8G8R8A8_SRGB && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR)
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
        self.swapchain = device.create_swapchain_khr(&info, None).unwrap();
        self.swapchain_images = device.get_swapchain_images_khr(self.swapchain).unwrap();
        Ok(())
    }

    unsafe fn create_swapchain_image_views(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        self.swapchain_image_views = self
            .swapchain_images
            .iter()
            .map(|i| Self::create_image_view(device, *i, self.swapchain_format, vk::ImageAspectFlags::COLOR))
            .collect();
        Ok(())
    }

    unsafe fn destroy_swapchain_objects(&mut self) {
        let device = self.device.as_ref().unwrap();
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
        for &fb in &self.framebuffers {
            device.destroy_framebuffer(fb, None);
        }
        self.framebuffers.clear();
        device.free_command_buffers(self.command_pool, &self.command_buffers);
        self.command_buffers.clear();
        device.destroy_swapchain_khr(self.swapchain, None);
        self.swapchain = vk::SwapchainKHR::null();
    }

    // ---- Render pass ----

    unsafe fn create_render_pass(&mut self, instance: &Instance) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        self.depth_format = Self::get_depth_format(instance, self.physical_device);

        let color_att = vk::AttachmentDescription::builder()
            .format(self.swapchain_format)
            .samples(vk::SampleCountFlags::_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::PRESENT_SRC_KHR);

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
                vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            );

        let subpasses = &[subpass];
        let dependencies = &[dep];
        let info = vk::RenderPassCreateInfo::builder()
            .attachments(attachments)
            .subpasses(subpasses)
            .dependencies(dependencies);

        self.render_pass = device.create_render_pass(&info, None).unwrap();
        Ok(())
    }

    // ---- Descriptor set layout ----

    unsafe fn create_descriptor_set_layout(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();

        let ubo_binding = vk::DescriptorSetLayoutBinding::builder()
            .binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX);

        let tex_binding = vk::DescriptorSetLayoutBinding::builder()
            .binding(1)
            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT);

        let sampler_binding = vk::DescriptorSetLayoutBinding::builder()
            .binding(2)
            .descriptor_type(vk::DescriptorType::SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT);

        let bindings = &[ubo_binding, tex_binding, sampler_binding];
        let info = vk::DescriptorSetLayoutCreateInfo::builder().bindings(bindings);
        self.descriptor_set_layout = device.create_descriptor_set_layout(&info, None).unwrap();
        Ok(())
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
            .width(self.swapchain_extent.width as f32)
            .height(self.swapchain_extent.height as f32)
            .min_depth(0.0)
            .max_depth(1.0);

        let scissor = vk::Rect2D::builder()
            .offset(vk::Offset2D { x: 0, y: 0 })
            .extent(self.swapchain_extent);

        let viewports = [viewport];
        let scissors = [scissor];
        let viewport_state = vk::PipelineViewportStateCreateInfo::builder()
            .viewports(&viewports)
            .scissors(&scissors);

        let rasterizer = vk::PipelineRasterizationStateCreateInfo::builder()
            .depth_clamp_enable(false)
            .rasterizer_discard_enable(false)
            .polygon_mode(vk::PolygonMode::FILL)
            .line_width(1.0)
            .cull_mode(vk::CullModeFlags::BACK)
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .depth_bias_enable(false);

        let multisample = vk::PipelineMultisampleStateCreateInfo::builder()
            .sample_shading_enable(false)
            .rasterization_samples(vk::SampleCountFlags::_1);

        let depth_stencil = vk::PipelineDepthStencilStateCreateInfo::builder()
            .depth_test_enable(true)
            .depth_write_enable(true)
            .depth_compare_op(vk::CompareOp::LESS)
            .depth_bounds_test_enable(false)
            .stencil_test_enable(false);

        let att = vk::PipelineColorBlendAttachmentState::builder()
            .color_write_mask(vk::ColorComponentFlags::all())
            .blend_enable(false);

        let atts = [att];
        let color_blend = vk::PipelineColorBlendStateCreateInfo::builder()
            .logic_op_enable(false)
            .logic_op(vk::LogicOp::COPY)
            .attachments(&atts)
            .blend_constants([0.0, 0.0, 0.0, 0.0]);

        let set_layouts = &[self.descriptor_set_layout];
        let layout_info = vk::PipelineLayoutCreateInfo::builder().set_layouts(set_layouts);
        self.pipeline_layout = device
            .create_pipeline_layout(&layout_info, None)
            .map_err(|_| RenderError::InitFailed("Failed to create pipeline layout".into()))?;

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
            .layout(self.pipeline_layout)
            .render_pass(self.render_pass)
            .subpass(0);

        self.pipeline = device
            .create_graphics_pipelines(vk::PipelineCache::null(), &[info], None)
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

    unsafe fn vertex_attribute_descriptions() -> [vk::VertexInputAttributeDescription; 2] {
        let pos = vk::VertexInputAttributeDescription::builder()
            .binding(0)
            .location(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(0)
            .build();
        let tex = vk::VertexInputAttributeDescription::builder()
            .binding(0)
            .location(1)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(size_of::<[f32; 3]>() as u32)
            .build();
        [pos, tex]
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

    unsafe fn create_command_buffers(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let info = vk::CommandBufferAllocateInfo::builder()
            .command_pool(self.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(self.framebuffers.len() as u32);
        self.command_buffers = device.allocate_command_buffers(&info).unwrap();
        Ok(())
    }

    unsafe fn create_sync_objects(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let sem_info = vk::SemaphoreCreateInfo::builder();
        let fence_info = vk::FenceCreateInfo::builder().flags(vk::FenceCreateFlags::SIGNALED);
        self.image_available = device.create_semaphore(&sem_info, None).unwrap();
        self.render_finished = device.create_semaphore(&sem_info, None).unwrap();
        self.in_flight_fence = device.create_fence(&fence_info, None).unwrap();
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

    // ---- Vertex / index buffers ----

    unsafe fn create_vertex_buffer(&mut self, instance: &Instance) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let size = std::mem::size_of_val(CUBE_VERTICES) as u64;

        let (staging, staging_mem) = Self::create_buffer(
            device, instance, self.physical_device, size,
            vk::BufferUsageFlags::TRANSFER_SRC,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        );

        let ptr = device.map_memory(staging_mem, 0, size, vk::MemoryMapFlags::empty()).unwrap();
        std::ptr::copy_nonoverlapping(CUBE_VERTICES.as_ptr() as *const u8, ptr.cast(), size as usize);
        device.unmap_memory(staging_mem);

        let (buf, mem) = Self::create_buffer(
            device, instance, self.physical_device, size,
            vk::BufferUsageFlags::TRANSFER_DST | vk::BufferUsageFlags::VERTEX_BUFFER,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        );

        self.vertex_buffer = buf;
        self.vertex_buffer_memory = mem;

        Self::copy_buffer(device, self.command_pool, self.graphics_queue, staging, buf, size);

        device.destroy_buffer(staging, None);
        device.free_memory(staging_mem, None);
        Ok(())
    }

    unsafe fn create_index_buffer(&mut self, instance: &Instance) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let size = std::mem::size_of_val(CUBE_INDICES) as u64;

        let (staging, staging_mem) = Self::create_buffer(
            device, instance, self.physical_device, size,
            vk::BufferUsageFlags::TRANSFER_SRC,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        );

        let ptr = device.map_memory(staging_mem, 0, size, vk::MemoryMapFlags::empty()).unwrap();
        std::ptr::copy_nonoverlapping(CUBE_INDICES.as_ptr() as *const u8, ptr.cast(), size as usize);
        device.unmap_memory(staging_mem);

        let (buf, mem) = Self::create_buffer(
            device, instance, self.physical_device, size,
            vk::BufferUsageFlags::TRANSFER_DST | vk::BufferUsageFlags::INDEX_BUFFER,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        );

        self.index_buffer = buf;
        self.index_buffer_memory = mem;

        Self::copy_buffer(device, self.command_pool, self.graphics_queue, staging, buf, size);

        device.destroy_buffer(staging, None);
        device.free_memory(staging_mem, None);
        Ok(())
    }

    // ---- Uniform buffer ----

    unsafe fn create_uniform_buffer(&mut self, instance: &Instance) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let size = size_of::<UniformBufferObject>() as u64;

        let (buf, mem) = Self::create_buffer(
            device, instance, self.physical_device, size,
            vk::BufferUsageFlags::UNIFORM_BUFFER,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        );

        self.uniform_buffer = buf;
        self.uniform_buffer_memory = mem;
        self.uniform_buffer_mapped = device
            .map_memory(mem, 0, size, vk::MemoryMapFlags::empty())
            .unwrap()
            .cast();
        Ok(())
    }

    // ---- Texture ----

    unsafe fn create_texture_image(&mut self, instance: &Instance) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let tex_width = 16u32;
        let tex_height = 16u32;

        let mut pixels = Vec::with_capacity((tex_width * tex_height * 4) as usize);
        for y in 0..tex_height {
            for x in 0..tex_width {
                let is_white = ((x / 2) + (y / 2)) % 2 == 0;
                if is_white {
                    pixels.extend_from_slice(&[255, 255, 255, 255]);
                } else {
                    pixels.extend_from_slice(&[128, 64, 0, 255]);
                }
            }
        }
        let image_size = (tex_width * tex_height * 4) as u64;

        let (staging, staging_mem) = Self::create_buffer(
            device, instance, self.physical_device, image_size,
            vk::BufferUsageFlags::TRANSFER_SRC,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        );

        let ptr = device.map_memory(staging_mem, 0, image_size, vk::MemoryMapFlags::empty()).unwrap();
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), ptr.cast(), pixels.len());
        device.unmap_memory(staging_mem);

        let (image, mem) = Self::create_image(
            device, instance, self.physical_device,
            tex_width, tex_height,
            vk::Format::R8G8B8A8_SRGB,
            vk::ImageTiling::OPTIMAL,
            vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        );

        self.texture_image = image;
        self.texture_image_memory = mem;

        Self::transition_image_layout(
            device, self.command_pool, self.graphics_queue,
            image, vk::Format::R8G8B8A8_SRGB,
            vk::ImageLayout::UNDEFINED, vk::ImageLayout::TRANSFER_DST_OPTIMAL,
        );
        Self::copy_buffer_to_image(
            device, self.command_pool, self.graphics_queue,
            staging, image, tex_width, tex_height,
        );
        Self::transition_image_layout(
            device, self.command_pool, self.graphics_queue,
            image, vk::Format::R8G8B8A8_SRGB,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        );

        device.destroy_buffer(staging, None);
        device.free_memory(staging_mem, None);
        Ok(())
    }

    unsafe fn create_texture_image_view(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        self.texture_image_view = Self::create_image_view(
            device,
            self.texture_image,
            vk::Format::R8G8B8A8_SRGB,
            vk::ImageAspectFlags::COLOR,
        );
        Ok(())
    }

    unsafe fn create_texture_sampler(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let info = vk::SamplerCreateInfo::builder()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::REPEAT)
            .address_mode_v(vk::SamplerAddressMode::REPEAT)
            .address_mode_w(vk::SamplerAddressMode::REPEAT)
            .anisotropy_enable(true)
            .max_anisotropy(16.0)
            .border_color(vk::BorderColor::INT_OPAQUE_BLACK)
            .unnormalized_coordinates(false)
            .compare_enable(false)
            .compare_op(vk::CompareOp::ALWAYS)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
            .mip_lod_bias(0.0)
            .min_lod(0.0)
            .max_lod(0.0);
        self.texture_sampler = device.create_sampler(&info, None).unwrap();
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
        ];
        let info = vk::DescriptorPoolCreateInfo::builder()
            .pool_sizes(pool_sizes)
            .max_sets(1);
        self.descriptor_pool = device.create_descriptor_pool(&info, None).unwrap();
        Ok(())
    }

    unsafe fn create_descriptor_sets(&mut self) -> Result<(), RenderError> {
        let device = self.device.as_ref().unwrap();
        let layouts = &[self.descriptor_set_layout];
        let info = vk::DescriptorSetAllocateInfo::builder()
            .descriptor_pool(self.descriptor_pool)
            .set_layouts(layouts);
        self.descriptor_sets = device.allocate_descriptor_sets(&info).unwrap();

        let buf_info = vk::DescriptorBufferInfo::builder()
            .buffer(self.uniform_buffer)
            .offset(0)
            .range(size_of::<UniformBufferObject>() as u64);

        let tex_info = vk::DescriptorImageInfo::builder()
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .image_view(self.texture_image_view);

        let samp_info = vk::DescriptorImageInfo::builder()
            .sampler(self.texture_sampler);

        let buf_infos = [buf_info];
        let tex_infos = [tex_info];
        let samp_infos = [samp_info];

        let write0 = vk::WriteDescriptorSet::builder()
            .dst_set(self.descriptor_sets[0])
            .dst_binding(0)
            .dst_array_element(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .buffer_info(&buf_infos);
        let write1 = vk::WriteDescriptorSet::builder()
            .dst_set(self.descriptor_sets[0])
            .dst_binding(1)
            .dst_array_element(0)
            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
            .image_info(&tex_infos);
        let write2 = vk::WriteDescriptorSet::builder()
            .dst_set(self.descriptor_sets[0])
            .dst_binding(2)
            .dst_array_element(0)
            .descriptor_type(vk::DescriptorType::SAMPLER)
            .image_info(&samp_infos);

        let writes = &[write0, write1, write2];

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
                let atts = &[*i, self.depth_image_view];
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
        let mem_type = Self::find_memory_type(instance, physical_device, reqs.memory_type_bits, properties);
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
    ) -> (vk::Image, vk::DeviceMemory) {
        let info = vk::ImageCreateInfo::builder()
            .image_type(vk::ImageType::_2D)
            .extent(vk::Extent3D { width, height, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .format(format)
            .tiling(tiling)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .samples(vk::SampleCountFlags::_1);
        let image = device.create_image(&info, None).unwrap();
        let reqs = device.get_image_memory_requirements(image);
        let mem_type = Self::find_memory_type(instance, physical_device, reqs.memory_type_bits, properties);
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
        let components = vk::ComponentMapping::builder()
            .r(vk::ComponentSwizzle::IDENTITY)
            .g(vk::ComponentSwizzle::IDENTITY)
            .b(vk::ComponentSwizzle::IDENTITY)
            .a(vk::ComponentSwizzle::IDENTITY);
        let subres = vk::ImageSubresourceRange::builder()
            .aspect_mask(aspects)
            .base_mip_level(0)
            .level_count(1)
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

    unsafe fn copy_buffer_to_image(
        device: &Device,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        buffer: vk::Buffer,
        image: vk::Image,
        width: u32,
        height: u32,
    ) {
        let buf = Self::begin_single_time_commands(device, command_pool);
        let regions = &[vk::BufferImageCopy::builder()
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
            .image_extent(vk::Extent3D { width, height, depth: 1 })];
        device.cmd_copy_buffer_to_image(
            buf, buffer, image, vk::ImageLayout::TRANSFER_DST_OPTIMAL, regions,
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

        let aspect = if new_layout == vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL {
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
                (vk::PipelineStageFlags::TOP_OF_PIPE, vk::PipelineStageFlags::TRANSFER)
            }
            (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL) => {
                barrier = barrier
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ);
                (vk::PipelineStageFlags::TRANSFER, vk::PipelineStageFlags::FRAGMENT_SHADER)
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
                let props = unsafe { instance.get_physical_device_format_properties(physical_device, *f) };
                props.optimal_tiling_features.contains(features)
            })
            .expect("Failed to find supported depth format")
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            if let (Some(device), Some(instance)) = (self.device.take(), self.instance.take()) {
                device.device_wait_idle().unwrap();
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
        device.destroy_descriptor_pool(self.descriptor_pool, None);
        self.descriptor_pool = vk::DescriptorPool::null();
        device.destroy_descriptor_set_layout(self.descriptor_set_layout, None);
        self.descriptor_set_layout = vk::DescriptorSetLayout::null();

        device.destroy_sampler(self.texture_sampler, None);
        self.texture_sampler = vk::Sampler::null();
        device.destroy_image_view(self.texture_image_view, None);
        self.texture_image_view = vk::ImageView::null();
        device.destroy_image(self.texture_image, None);
        self.texture_image = vk::Image::null();
        device.free_memory(self.texture_image_memory, None);
        self.texture_image_memory = vk::DeviceMemory::null();

        device.destroy_buffer(self.uniform_buffer, None);
        self.uniform_buffer = vk::Buffer::null();
        device.free_memory(self.uniform_buffer_memory, None);
        self.uniform_buffer_memory = vk::DeviceMemory::null();

        device.destroy_buffer(self.index_buffer, None);
        self.index_buffer = vk::Buffer::null();
        device.free_memory(self.index_buffer_memory, None);
        self.index_buffer_memory = vk::DeviceMemory::null();

        device.destroy_buffer(self.vertex_buffer, None);
        self.vertex_buffer = vk::Buffer::null();
        device.free_memory(self.vertex_buffer_memory, None);
        self.vertex_buffer_memory = vk::DeviceMemory::null();

        device.destroy_image_view(self.depth_image_view, None);
        self.depth_image_view = vk::ImageView::null();
        device.destroy_image(self.depth_image, None);
        self.depth_image = vk::Image::null();
        device.free_memory(self.depth_image_memory, None);
        self.depth_image_memory = vk::DeviceMemory::null();

        device.destroy_fence(self.in_flight_fence, None);
        self.in_flight_fence = vk::Fence::null();
        device.destroy_semaphore(self.render_finished, None);
        self.render_finished = vk::Semaphore::null();
        device.destroy_semaphore(self.image_available, None);
        self.image_available = vk::Semaphore::null();

        device.destroy_command_pool(self.command_pool, None);
        self.command_pool = vk::CommandPool::null();

        for &fb in &self.framebuffers {
            device.destroy_framebuffer(fb, None);
        }
        self.framebuffers.clear();

        device.destroy_pipeline(self.pipeline, None);
        self.pipeline = vk::Pipeline::null();
        device.destroy_pipeline_layout(self.pipeline_layout, None);
        self.pipeline_layout = vk::PipelineLayout::null();
        device.destroy_render_pass(self.render_pass, None);
        self.render_pass = vk::RenderPass::null();

        for &iv in &self.swapchain_image_views {
            device.destroy_image_view(iv, None);
        }
        self.swapchain_image_views.clear();

        device.destroy_swapchain_khr(self.swapchain, None);
        self.swapchain = vk::SwapchainKHR::null();

        device.destroy_device(None);
    }
}
