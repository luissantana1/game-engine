#![allow(
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    unsafe_op_in_unsafe_fn
)]

use std::mem::size_of;
use vulkanalia::prelude::v1_0::*;
use vulkanalia::vk;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::window::Window;

use crate::renderer::MAX_FRAMES_IN_FLIGHT;

include!(concat!(env!("OUT_DIR"), "/imgui_vert.rs"));
include!(concat!(env!("OUT_DIR"), "/imgui_frag.rs"));

/// Pixel sizes of the large fonts: multiples of the bitmap font's 13, so
/// they stay crisp.
const LARGE_FONT_SIZES: [f32; 7] = [13.0, 26.0, 39.0, 52.0, 78.0, 104.0, 208.0];

/// Vertices and indices of one frame in flight: the GPU may still be reading
/// the previous frame's, so each has its own.
#[derive(Clone, Copy, Default)]
struct FrameBuffers {
    vertex_buffer: vk::Buffer,
    vertex_memory: vk::DeviceMemory,
    vertex_capacity: usize,
    index_buffer: vk::Buffer,
    index_memory: vk::DeviceMemory,
    index_capacity: usize,
}

/// What a frame is drawn into.
pub struct Target<'a> {
    pub image_views: &'a [vk::ImageView],
    pub image_index: usize,
    pub width: u32,
    pub height: u32,
    /// Changes whenever the swapchain is recreated (with the device idle),
    /// which invalidates framebuffers of the old one.
    pub swapchain_generation: u64,
    /// The frame in flight, whose earlier GPU work is finished.
    pub frame: usize,
}

pub struct ImGuiOverlay {
    /// The renderer's device this was made on.
    pub(crate) device_generation: u64,
    large_fonts: Vec<(f32, imgui::FontId)>,
    ctx: imgui::Context,
    render_pass: vk::RenderPass,
    framebuffers: Vec<vk::Framebuffer>,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    descriptor_set_layout: vk::DescriptorSetLayout,
    descriptor_pool: vk::DescriptorPool,
    descriptor_set: vk::DescriptorSet,
    font_image: vk::Image,
    font_image_memory: vk::DeviceMemory,
    font_image_view: vk::ImageView,
    font_sampler: vk::Sampler,
    /// The swapchain `framebuffers` were made for (see [`Target`]).
    swapchain_generation: u64,
    frames: [FrameBuffers; MAX_FRAMES_IN_FLIGHT],
    mouse_pos: (f32, f32),
    mouse_down: [bool; 5],
    mouse_wheel: f32,
}

impl ImGuiOverlay {
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn new(
        device: &Device,
        instance: &Instance,
        physical_device: vk::PhysicalDevice,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        color_format: vk::Format,
        _depth_format: vk::Format,
        pipeline_cache: vk::PipelineCache,
        device_generation: u64,
    ) -> Self {
        let mut ctx = imgui::Context::create();
        ctx.set_ini_filename(None);
        {
            let io = ctx.io_mut();
            io.config_flags = imgui::ConfigFlags::DOCKING_ENABLE
                | imgui::ConfigFlags::VIEWPORTS_ENABLE
                | imgui::ConfigFlags::NAV_ENABLE_KEYBOARD;
        }

        // The first font is the default one (debug window).
        ctx.fonts()
            .add_font(&[imgui::FontSource::DefaultFontData { config: None }]);
        let large_fonts = LARGE_FONT_SIZES
            .iter()
            .map(|&size| {
                let config = Some(imgui::FontConfig {
                    size_pixels: size,
                    oversample_h: 1,
                    pixel_snap_h: true,
                    ..Default::default()
                });
                let source = imgui::FontSource::DefaultFontData { config };
                (size, ctx.fonts().add_font(&[source]))
            })
            .collect();
        let font_tex = ctx.fonts().build_rgba32_texture();
        let fw = font_tex.width;
        let fh = font_tex.height;
        let font_data = font_tex.data;

        let (font_image, font_image_memory) = Self::create_font_image(
            device,
            instance,
            physical_device,
            command_pool,
            graphics_queue,
            fw,
            fh,
            font_data,
        );

        let font_image_view = Self::create_image_view(
            device,
            font_image,
            vk::Format::R8G8B8A8_UNORM,
            vk::ImageAspectFlags::COLOR,
        );

        let font_sampler = {
            let info = vk::SamplerCreateInfo::builder()
                .mag_filter(vk::Filter::LINEAR)
                .min_filter(vk::Filter::LINEAR)
                .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .min_lod(0.0)
                .max_lod(1.0)
                .max_anisotropy(1.0);
            device.create_sampler(&info, None).unwrap()
        };

        let descriptor_set_layout = {
            let tex_binding = vk::DescriptorSetLayoutBinding::builder()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT);

            let samp_binding = vk::DescriptorSetLayoutBinding::builder()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT);

            let bindings = &[tex_binding, samp_binding];
            let info = vk::DescriptorSetLayoutCreateInfo::builder().bindings(bindings);
            device.create_descriptor_set_layout(&info, None).unwrap()
        };

        let descriptor_pool = {
            let pool_sizes = &[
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
            device.create_descriptor_pool(&info, None).unwrap()
        };

        let descriptor_set = {
            let layouts = [descriptor_set_layout];
            let info = vk::DescriptorSetAllocateInfo::builder()
                .descriptor_pool(descriptor_pool)
                .set_layouts(&layouts);
            let set = device.allocate_descriptor_sets(&info).unwrap()[0];

            let tex_info = vk::DescriptorImageInfo::builder()
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image_view(font_image_view);
            let tex_infos = [tex_info];

            let write0 = vk::WriteDescriptorSet::builder()
                .dst_set(set)
                .dst_binding(0)
                .dst_array_element(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&tex_infos);

            let samp_info = vk::DescriptorImageInfo::builder().sampler(font_sampler);
            let samp_infos = [samp_info];

            let write1 = vk::WriteDescriptorSet::builder()
                .dst_set(set)
                .dst_binding(1)
                .dst_array_element(0)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .image_info(&samp_infos);

            device.update_descriptor_sets(&[write0, write1], &[] as &[vk::CopyDescriptorSet]);
            set
        };

        let render_pass = {
            let color_att = vk::AttachmentDescription::builder()
                .format(color_format)
                .samples(vk::SampleCountFlags::_1)
                .load_op(vk::AttachmentLoadOp::LOAD)
                .store_op(vk::AttachmentStoreOp::STORE)
                .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                .initial_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                .final_layout(vk::ImageLayout::PRESENT_SRC_KHR);

            let color_ref = vk::AttachmentReference::builder()
                .attachment(0)
                .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);

            let color_refs = [color_ref];
            let subpass = vk::SubpassDescription::builder()
                .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
                .color_attachments(&color_refs);

            let dep = vk::SubpassDependency::builder()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
                .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
                .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE);

            let attachments = [color_att];
            let subpasses = [subpass];
            let dependencies = [dep];
            let info = vk::RenderPassCreateInfo::builder()
                .attachments(&attachments)
                .subpasses(&subpasses)
                .dependencies(&dependencies);

            device.create_render_pass(&info, None).unwrap()
        };

        let pipeline_layout = {
            let push_range = vk::PushConstantRange::builder()
                .stage_flags(vk::ShaderStageFlags::VERTEX)
                .offset(0)
                .size(16);
            let push_ranges = [push_range];
            let set_layouts = [descriptor_set_layout];
            let info = vk::PipelineLayoutCreateInfo::builder()
                .set_layouts(&set_layouts)
                .push_constant_ranges(&push_ranges);
            device.create_pipeline_layout(&info, None).unwrap()
        };

        let pipeline = Self::create_pipeline(device, render_pass, pipeline_layout, pipeline_cache);

        Self {
            device_generation,
            large_fonts,
            ctx,
            render_pass,
            framebuffers: Vec::new(),
            pipeline_layout,
            pipeline,
            descriptor_set_layout,
            descriptor_pool,
            descriptor_set,
            font_image,
            font_image_memory,
            font_image_view,
            font_sampler,
            // None yet: made on the first frame.
            swapchain_generation: u64::MAX,
            frames: Default::default(),
            mouse_pos: (0.0, 0.0),
            mouse_down: [false; 5],
            mouse_wheel: 0.0,
        }
    }

    pub fn handle_event(&mut self, event: &WindowEvent) {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse_pos = (position.x as f32, position.y as f32);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let idx = match button {
                    MouseButton::Left => 0,
                    MouseButton::Right => 1,
                    MouseButton::Middle => 2,
                    MouseButton::Back => 3,
                    MouseButton::Forward => 4,
                    _ => return,
                };
                self.mouse_down[idx] = *state == ElementState::Pressed;
            }
            WindowEvent::MouseWheel { delta, .. } => match delta {
                MouseScrollDelta::LineDelta(_, y) => self.mouse_wheel = *y,
                MouseScrollDelta::PixelDelta(p) => self.mouse_wheel = p.y as f32,
            },
            _ => {}
        }
    }

    pub fn new_frame(&mut self, window: &Window) -> &mut imgui::Ui {
        let io = self.ctx.io_mut();
        let size = window.inner_size();
        io.display_size = [size.width as f32, size.height as f32];
        let sf = window.scale_factor() as f32;
        io.display_framebuffer_scale = [sf, sf];
        io.mouse_pos = [self.mouse_pos.0, self.mouse_pos.1];
        io.mouse_down = self.mouse_down;
        io.mouse_wheel = self.mouse_wheel;
        self.mouse_wheel = 0.0;
        self.ctx.frame()
    }

    /// Fonts for text over the game, with their pixel sizes.
    pub fn large_fonts(&self) -> Vec<(f32, imgui::FontId)> {
        self.large_fonts.clone()
    }

    pub fn end_frame(&mut self) {
        self.ctx.render();
    }

    pub unsafe fn record_render(
        &mut self,
        device: &Device,
        instance: &Instance,
        physical_device: vk::PhysicalDevice,
        command_buffer: vk::CommandBuffer,
        target: &Target<'_>,
    ) {
        let &Target {
            image_index,
            width,
            height,
            ..
        } = target;
        if self.swapchain_generation != target.swapchain_generation {
            for fb in self.framebuffers.drain(..) {
                device.destroy_framebuffer(fb, None);
            }
            self.framebuffers = target
                .image_views
                .iter()
                .map(|iv| {
                    let attachments = &[*iv];
                    let info = vk::FramebufferCreateInfo::builder()
                        .render_pass(self.render_pass)
                        .attachments(attachments)
                        .width(width)
                        .height(height)
                        .layers(1);
                    device.create_framebuffer(&info, None).unwrap()
                })
                .collect();
            self.swapchain_generation = target.swapchain_generation;
        }
        let buffers = &mut self.frames[target.frame];

        let render_area = vk::Rect2D::builder()
            .offset(vk::Offset2D { x: 0, y: 0 })
            .extent(vk::Extent2D { width, height });

        let pass_info = vk::RenderPassBeginInfo::builder()
            .render_pass(self.render_pass)
            .framebuffer(self.framebuffers[image_index])
            .render_area(render_area);

        device.cmd_begin_render_pass(command_buffer, &pass_info, vk::SubpassContents::INLINE);

        let draw_data = self.ctx.render();
        if draw_data.total_vtx_count == 0 {
            device.cmd_end_render_pass(command_buffer);
            return;
        }

        if (draw_data.total_vtx_count as usize) > buffers.vertex_capacity {
            let new_cap = ((draw_data.total_vtx_count * 2).max(1024)) as usize;
            if buffers.vertex_buffer != vk::Buffer::null() {
                device.destroy_buffer(buffers.vertex_buffer, None);
                device.free_memory(buffers.vertex_memory, None);
            }
            let size = (new_cap as u64) * size_of::<imgui::DrawVert>() as u64;
            let (buf, mem) = Self::create_buffer(
                device,
                instance,
                physical_device,
                size,
                vk::BufferUsageFlags::VERTEX_BUFFER,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            );
            buffers.vertex_buffer = buf;
            buffers.vertex_memory = mem;
            buffers.vertex_capacity = new_cap;
        }

        if (draw_data.total_idx_count as usize) > buffers.index_capacity {
            let new_cap = ((draw_data.total_idx_count * 2).max(1024)) as usize;
            if buffers.index_buffer != vk::Buffer::null() {
                device.destroy_buffer(buffers.index_buffer, None);
                device.free_memory(buffers.index_memory, None);
            }
            let size = (new_cap as u64) * size_of::<u16>() as u64;
            let (buf, mem) = Self::create_buffer(
                device,
                instance,
                physical_device,
                size,
                vk::BufferUsageFlags::INDEX_BUFFER,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            );
            buffers.index_buffer = buf;
            buffers.index_memory = mem;
            buffers.index_capacity = new_cap;
        }

        let vert_size = (draw_data.total_vtx_count as u64) * size_of::<imgui::DrawVert>() as u64;
        let idx_size = (draw_data.total_idx_count as u64) * size_of::<u16>() as u64;

        let vert_ptr = device
            .map_memory(
                buffers.vertex_memory,
                0,
                vert_size,
                vk::MemoryMapFlags::empty(),
            )
            .unwrap()
            .cast::<imgui::DrawVert>();
        let idx_ptr = device
            .map_memory(
                buffers.index_memory,
                0,
                idx_size,
                vk::MemoryMapFlags::empty(),
            )
            .unwrap()
            .cast::<u16>();

        let mut v_off = 0usize;
        let mut i_off = 0usize;
        for dl in draw_data.draw_lists() {
            let verts = dl.vtx_buffer();
            std::slice::from_raw_parts_mut(vert_ptr.add(v_off), verts.len()).copy_from_slice(verts);
            v_off += verts.len();

            let idxs = dl.idx_buffer();
            std::slice::from_raw_parts_mut(idx_ptr.add(i_off), idxs.len()).copy_from_slice(idxs);
            i_off += idxs.len();
        }

        device.unmap_memory(buffers.vertex_memory);
        device.unmap_memory(buffers.index_memory);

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

        let scale = [2.0 / width as f32, -2.0 / height as f32];
        let translate = [-1.0f32, 1.0f32];

        let vp = vk::Viewport::builder()
            .x(0.0)
            .y(0.0)
            .width(width as f32)
            .height(height as f32)
            .min_depth(0.0)
            .max_depth(1.0);
        device.cmd_set_viewport(command_buffer, 0, &[vp]);

        let mut v_off = 0u32;
        let mut i_off = 0u32;

        for dl in draw_data.draw_lists() {
            for cmd in dl.commands() {
                if let imgui::DrawCmd::Elements {
                    count, cmd_params, ..
                } = cmd
                {
                    let clip = cmd_params.clip_rect;
                    if clip[0] < width as f32
                        && clip[1] < height as f32
                        && clip[2] >= 0.0
                        && clip[3] >= 0.0
                    {
                        let sx = clip[0].max(0.0) as i32;
                        let sy = clip[1].max(0.0) as i32;
                        let sw = ((clip[2] - clip[0]).max(0.0) as u32).min(width - sx as u32);
                        let sh = ((clip[3] - clip[1]).max(0.0) as u32).min(height - sy as u32);
                        let scissor = vk::Rect2D::builder()
                            .offset(vk::Offset2D { x: sx, y: sy })
                            .extent(vk::Extent2D {
                                width: sw,
                                height: sh,
                            });
                        device.cmd_set_scissor(command_buffer, 0, &[scissor]);
                    }

                    let pc: [f32; 4] = [scale[0], scale[1], translate[0], translate[1]];
                    let pc_bytes =
                        std::slice::from_raw_parts(&pc as *const [f32; 4] as *const u8, 16);
                    device.cmd_push_constants(
                        command_buffer,
                        self.pipeline_layout,
                        vk::ShaderStageFlags::VERTEX,
                        0,
                        pc_bytes,
                    );

                    device.cmd_bind_vertex_buffers(
                        command_buffer,
                        0,
                        &[buffers.vertex_buffer],
                        &[0],
                    );
                    device.cmd_bind_index_buffer(
                        command_buffer,
                        buffers.index_buffer,
                        0,
                        vk::IndexType::UINT16,
                    );
                    device.cmd_draw_indexed(
                        command_buffer,
                        count as u32,
                        1,
                        cmd_params.idx_offset as u32 + i_off,
                        cmd_params.vtx_offset as i32 + v_off as i32,
                        0,
                    );
                }
            }
            v_off += dl.vtx_buffer().len() as u32;
            i_off += dl.idx_buffer().len() as u32;
        }

        device.cmd_end_render_pass(command_buffer);
    }

    pub unsafe fn cleanup(&mut self, device: &Device) {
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
        if self.render_pass != vk::RenderPass::null() {
            device.destroy_render_pass(self.render_pass, None);
            self.render_pass = vk::RenderPass::null();
        }
        if self.descriptor_pool != vk::DescriptorPool::null() {
            device.destroy_descriptor_pool(self.descriptor_pool, None);
            self.descriptor_pool = vk::DescriptorPool::null();
        }
        if self.descriptor_set_layout != vk::DescriptorSetLayout::null() {
            device.destroy_descriptor_set_layout(self.descriptor_set_layout, None);
            self.descriptor_set_layout = vk::DescriptorSetLayout::null();
        }
        if self.font_sampler != vk::Sampler::null() {
            device.destroy_sampler(self.font_sampler, None);
            self.font_sampler = vk::Sampler::null();
        }
        if self.font_image_view != vk::ImageView::null() {
            device.destroy_image_view(self.font_image_view, None);
        }
        if self.font_image != vk::Image::null() {
            device.destroy_image(self.font_image, None);
        }
        if self.font_image_memory != vk::DeviceMemory::null() {
            device.free_memory(self.font_image_memory, None);
        }
        for b in std::mem::take(&mut self.frames) {
            // Null handles are ignored.
            device.destroy_buffer(b.vertex_buffer, None);
            device.free_memory(b.vertex_memory, None);
            device.destroy_buffer(b.index_buffer, None);
            device.free_memory(b.index_memory, None);
        }
    }

    // ---- Vulkan helpers ----

    unsafe fn create_font_image(
        device: &Device,
        instance: &Instance,
        physical_device: vk::PhysicalDevice,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        width: u32,
        height: u32,
        data: &[u8],
    ) -> (vk::Image, vk::DeviceMemory) {
        let (image, memory) = Self::create_image(
            device,
            instance,
            physical_device,
            width,
            height,
            vk::Format::R8G8B8A8_UNORM,
            vk::ImageTiling::OPTIMAL,
            vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
            vk::SampleCountFlags::_1,
        );

        let size = (width as u64) * (height as u64) * 4;
        let (staging, staging_mem) = Self::create_buffer(
            device,
            instance,
            physical_device,
            size,
            vk::BufferUsageFlags::TRANSFER_SRC,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        );
        let ptr = device
            .map_memory(staging_mem, 0, size, vk::MemoryMapFlags::empty())
            .unwrap();
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr.cast(), size as usize);
        device.unmap_memory(staging_mem);

        Self::transition_image_layout(
            device,
            command_pool,
            graphics_queue,
            image,
            vk::Format::R8G8B8A8_UNORM,
            vk::ImageLayout::UNDEFINED,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
        );

        let buf = Self::begin_single_time_commands(device, command_pool);
        device.cmd_copy_buffer_to_image(
            buf,
            staging,
            image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &[vk::BufferImageCopy::builder()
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
                })],
        );
        Self::end_single_time_commands(device, command_pool, graphics_queue, buf);

        Self::transition_image_layout(
            device,
            command_pool,
            graphics_queue,
            image,
            vk::Format::R8G8B8A8_UNORM,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        );

        device.destroy_buffer(staging, None);
        device.free_memory(staging_mem, None);
        (image, memory)
    }

    unsafe fn create_pipeline(
        device: &Device,
        render_pass: vk::RenderPass,
        pipeline_layout: vk::PipelineLayout,
        pipeline_cache: vk::PipelineCache,
    ) -> vk::Pipeline {
        let vert = Self::create_shader_module(device, IMGUI_VERT_SHADER);
        let frag = Self::create_shader_module(device, IMGUI_FRAG_SHADER);

        let vert_stage = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vert)
            .name(b"main\0");
        let frag_stage = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(frag)
            .name(b"main\0");

        let binding = vk::VertexInputBindingDescription::builder()
            .binding(0)
            .stride(size_of::<imgui::DrawVert>() as u32)
            .input_rate(vk::VertexInputRate::VERTEX);
        let binding_descs = [binding];

        let pos_att = vk::VertexInputAttributeDescription::builder()
            .binding(0)
            .location(0)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(0);
        let uv_att = vk::VertexInputAttributeDescription::builder()
            .binding(0)
            .location(1)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(8);
        let col_att = vk::VertexInputAttributeDescription::builder()
            .binding(0)
            .location(2)
            .format(vk::Format::R8G8B8A8_UNORM)
            .offset(16);
        let attr_descs = [pos_att, uv_att, col_att];

        let vertex_input = vk::PipelineVertexInputStateCreateInfo::builder()
            .vertex_binding_descriptions(&binding_descs)
            .vertex_attribute_descriptions(&attr_descs);

        let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::builder()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST)
            .primitive_restart_enable(false);

        let viewports = [vk::Viewport::builder()
            .x(0.0)
            .y(0.0)
            .width(1.0)
            .height(1.0)
            .min_depth(0.0)
            .max_depth(1.0)];
        let scissors = [vk::Rect2D::builder()
            .offset(vk::Offset2D { x: 0, y: 0 })
            .extent(vk::Extent2D {
                width: 1,
                height: 1,
            })];
        let viewport_state = vk::PipelineViewportStateCreateInfo::builder()
            .viewports(&viewports)
            .scissors(&scissors);

        let rasterizer = vk::PipelineRasterizationStateCreateInfo::builder()
            .depth_clamp_enable(false)
            .rasterizer_discard_enable(false)
            .polygon_mode(vk::PolygonMode::FILL)
            .line_width(1.0)
            .cull_mode(vk::CullModeFlags::NONE)
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .depth_bias_enable(false);

        let multisample = vk::PipelineMultisampleStateCreateInfo::builder()
            .sample_shading_enable(false)
            .rasterization_samples(vk::SampleCountFlags::_1);

        let depth_stencil = vk::PipelineDepthStencilStateCreateInfo::builder()
            .depth_test_enable(false)
            .depth_write_enable(false)
            .depth_compare_op(vk::CompareOp::ALWAYS)
            .depth_bounds_test_enable(false)
            .stencil_test_enable(false);

        let att = vk::PipelineColorBlendAttachmentState::builder()
            .color_write_mask(vk::ColorComponentFlags::all())
            .blend_enable(true)
            .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .alpha_blend_op(vk::BlendOp::ADD);
        let atts = [att];
        let color_blend = vk::PipelineColorBlendStateCreateInfo::builder()
            .logic_op_enable(false)
            .logic_op(vk::LogicOp::COPY)
            .attachments(&atts)
            .blend_constants([0.0, 0.0, 0.0, 0.0]);

        let dynamic_states = &[vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic = vk::PipelineDynamicStateCreateInfo::builder().dynamic_states(dynamic_states);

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
            .layout(pipeline_layout)
            .render_pass(render_pass)
            .subpass(0);

        let pipeline = device
            .create_graphics_pipelines(pipeline_cache, &[info], None)
            .unwrap()
            .0[0];

        device.destroy_shader_module(vert, None);
        device.destroy_shader_module(frag, None);
        pipeline
    }

    unsafe fn create_shader_module(device: &Device, code: &[u32]) -> vk::ShaderModule {
        let info = vk::ShaderModuleCreateInfo::builder()
            .code(code)
            .code_size(code.len() * 4);
        device.create_shader_module(&info, None).unwrap()
    }

    unsafe fn create_buffer(
        device: &Device,
        instance: &Instance,
        physical_device: vk::PhysicalDevice,
        size: u64,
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

    unsafe fn create_image_view(
        device: &Device,
        image: vk::Image,
        format: vk::Format,
        aspects: vk::ImageAspectFlags,
    ) -> vk::ImageView {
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
            .components(
                vk::ComponentMapping::builder()
                    .r(vk::ComponentSwizzle::IDENTITY)
                    .g(vk::ComponentSwizzle::IDENTITY)
                    .b(vk::ComponentSwizzle::IDENTITY)
                    .a(vk::ComponentSwizzle::IDENTITY),
            )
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

    unsafe fn transition_image_layout(
        device: &Device,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        image: vk::Image,
        format: vk::Format,
        old_layout: vk::ImageLayout,
        new_layout: vk::ImageLayout,
    ) {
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

        let (src_stage, dst_stage, src_access, dst_access) = match (old_layout, new_layout) {
            (vk::ImageLayout::UNDEFINED, vk::ImageLayout::TRANSFER_DST_OPTIMAL) => (
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::AccessFlags::empty(),
                vk::AccessFlags::TRANSFER_WRITE,
            ),
            (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL) => (
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::AccessFlags::TRANSFER_WRITE,
                vk::AccessFlags::SHADER_READ,
            ),
            (vk::ImageLayout::UNDEFINED, vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL) => (
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
                vk::AccessFlags::empty(),
                vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ
                    | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            ),
            (vk::ImageLayout::UNDEFINED, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL) => (
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::AccessFlags::empty(),
                vk::AccessFlags::SHADER_READ,
            ),
            (
                vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL,
                vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
            ) => (
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
                vk::AccessFlags::SHADER_READ,
                vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            ),
            _ => panic!("Unsupported layout transition"),
        };

        let barrier = vk::ImageMemoryBarrier::builder()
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
            )
            .src_access_mask(src_access)
            .dst_access_mask(dst_access);

        let buf = Self::begin_single_time_commands(device, command_pool);
        device.cmd_pipeline_barrier(
            buf,
            src_stage,
            dst_stage,
            vk::DependencyFlags::empty(),
            &[] as &[vk::MemoryBarrier],
            &[] as &[vk::BufferMemoryBarrier],
            &[barrier],
        );
        Self::end_single_time_commands(device, command_pool, graphics_queue, buf);
    }

    unsafe fn begin_single_time_commands(
        device: &Device,
        command_pool: vk::CommandPool,
    ) -> vk::CommandBuffer {
        let alloc = vk::CommandBufferAllocateInfo::builder()
            .command_pool(command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let buf = device.allocate_command_buffers(&alloc).unwrap()[0];
        let begin = vk::CommandBufferBeginInfo::builder()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        device.begin_command_buffer(buf, &begin).unwrap();
        buf
    }

    unsafe fn end_single_time_commands(
        device: &Device,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        buf: vk::CommandBuffer,
    ) {
        device.end_command_buffer(buf).unwrap();
        device
            .queue_submit(
                graphics_queue,
                &[vk::SubmitInfo::builder().command_buffers(&[buf])],
                vk::Fence::null(),
            )
            .unwrap();
        device.queue_wait_idle(graphics_queue).unwrap();
        device.free_command_buffers(command_pool, &[buf]);
    }
}
