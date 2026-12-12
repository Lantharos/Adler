use std::ffi::c_void;

use adler_scene::{BatchKind, DisplayList};
use adler_text::GlyphAtlas;
use ash::vk;

use crate::Error;
use crate::atlas::AtlasTexture;
use crate::frame::Frame;
use crate::gpu::Gpu;
use crate::pipelines::Pipelines;
use crate::swapchain::{Swapchain, color_range};

const FRAMES_IN_FLIGHT: usize = 2;

pub struct Renderer {
    gpu: Gpu,
    surface: vk::SurfaceKHR,
    swapchain: Swapchain,
    pipelines: Pipelines,
    atlas: AtlasTexture,
    descriptor_pool: vk::DescriptorPool,
    descriptor_set: vk::DescriptorSet,
    frames: Vec<Frame>,
    current: usize,
    size: (u32, u32),
    stale: bool,
}

impl Renderer {
    pub fn new(
        display: *mut c_void,
        surface: *mut c_void,
        size: (u32, u32),
        atlas_size: u32,
    ) -> Result<Self, Error> {
        let (gpu, surface) = Gpu::new(display, surface)?;
        let swapchain = Swapchain::new(&gpu, surface, size, vk::SwapchainKHR::null())?;
        let pipelines = Pipelines::new(&gpu, swapchain.format)?;
        let atlas = AtlasTexture::new(&gpu, atlas_size)?;
        let (descriptor_pool, descriptor_set) = descriptors(&gpu, &pipelines, &atlas)?;
        let staging_bytes = u64::from(atlas_size) * u64::from(atlas_size);
        let frames = (0..FRAMES_IN_FLIGHT)
            .map(|_| Frame::new(&gpu, staging_bytes))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            gpu,
            surface,
            swapchain,
            pipelines,
            atlas,
            descriptor_pool,
            descriptor_set,
            frames,
            current: 0,
            size,
            stale: false,
        })
    }

    pub fn resize(&mut self, size: (u32, u32)) {
        if self.size != size {
            self.size = size;
            self.stale = true;
        }
    }

    pub fn render(
        &mut self,
        list: &DisplayList,
        atlas: &mut GlyphAtlas,
        clear: [f32; 4],
    ) -> Result<(), Error> {
        if self.stale {
            self.recreate_swapchain()?;
        }
        let frame = &self.frames[self.current];
        unsafe {
            self.gpu
                .device
                .wait_for_fences(&[frame.fence], true, u64::MAX)?
        };
        let acquired = unsafe {
            self.gpu.swapchain_fns.acquire_next_image(
                self.swapchain.handle,
                u64::MAX,
                frame.acquired,
                vk::Fence::null(),
            )
        };
        let index = match acquired {
            Ok((index, suboptimal)) => {
                self.stale |= suboptimal;
                index
            }
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                self.recreate_swapchain()?;
                return self.render(list, atlas, clear);
            }
            Err(error) => return Err(error.into()),
        };
        unsafe { self.gpu.device.reset_fences(&[frame.fence])? };

        let frame = &mut self.frames[self.current];
        frame
            .quads
            .write(&self.gpu, bytemuck::cast_slice(&list.quads))?;
        frame
            .glyphs
            .write(&self.gpu, bytemuck::cast_slice(&list.glyphs))?;
        frame.begin(&self.gpu)?;
        self.atlas
            .record_upload(&self.gpu, frame.cmd, &mut frame.staging, atlas);
        let frame = &self.frames[self.current];
        self.record_draw(frame, index as usize, list, clear);

        let device = &self.gpu.device;
        unsafe {
            device.end_command_buffer(frame.cmd)?;
            let waits = [vk::SemaphoreSubmitInfo::default()
                .semaphore(frame.acquired)
                .stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)];
            let signals = [vk::SemaphoreSubmitInfo::default()
                .semaphore(self.swapchain.presented[index as usize])
                .stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)];
            let commands = [vk::CommandBufferSubmitInfo::default().command_buffer(frame.cmd)];
            device.queue_submit2(
                self.gpu.queue,
                &[vk::SubmitInfo2::default()
                    .wait_semaphore_infos(&waits)
                    .command_buffer_infos(&commands)
                    .signal_semaphore_infos(&signals)],
                frame.fence,
            )?;
        }

        let wait = [self.swapchain.presented[index as usize]];
        let swapchains = [self.swapchain.handle];
        let indices = [index];
        let presented = unsafe {
            self.gpu.swapchain_fns.queue_present(
                self.gpu.queue,
                &vk::PresentInfoKHR::default()
                    .wait_semaphores(&wait)
                    .swapchains(&swapchains)
                    .image_indices(&indices),
            )
        };
        match presented {
            Ok(suboptimal) => self.stale |= suboptimal,
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => self.stale = true,
            Err(error) => return Err(error.into()),
        }
        self.current = (self.current + 1) % FRAMES_IN_FLIGHT;
        Ok(())
    }

    fn record_draw(&self, frame: &Frame, index: usize, list: &DisplayList, clear: [f32; 4]) {
        let device = &self.gpu.device;
        let cmd = frame.cmd;
        let image = self.swapchain.images[index];
        let extent = self.swapchain.extent;
        image_barrier(
            device,
            cmd,
            image,
            (
                vk::ImageLayout::UNDEFINED,
                vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
                vk::AccessFlags2::NONE,
            ),
            (
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
                vk::AccessFlags2::COLOR_ATTACHMENT_WRITE,
            ),
        );
        let attachments = [vk::RenderingAttachmentInfo::default()
            .image_view(self.swapchain.views[index])
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .clear_value(vk::ClearValue {
                color: vk::ClearColorValue { float32: clear },
            })];
        let area = vk::Rect2D {
            offset: vk::Offset2D::default(),
            extent,
        };
        let atlas = self.atlas.size as f32;
        let constants = [extent.width as f32, extent.height as f32, atlas, atlas];
        unsafe {
            device.cmd_begin_rendering(
                cmd,
                &vk::RenderingInfo::default()
                    .render_area(area)
                    .layer_count(1)
                    .color_attachments(&attachments),
            );
            device.cmd_set_viewport(
                cmd,
                0,
                &[vk::Viewport {
                    x: 0.0,
                    y: 0.0,
                    width: extent.width as f32,
                    height: extent.height as f32,
                    min_depth: 0.0,
                    max_depth: 1.0,
                }],
            );
            device.cmd_set_scissor(cmd, 0, &[area]);
            device.cmd_push_constants(
                cmd,
                self.pipelines.layout,
                vk::ShaderStageFlags::VERTEX,
                0,
                bytemuck::cast_slice(&constants),
            );
            device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipelines.layout,
                0,
                &[self.descriptor_set],
                &[],
            );
            for batch in &list.batches {
                let (pipeline, buffer) = match batch.kind {
                    BatchKind::Quads => (self.pipelines.quad, frame.quads.buffer),
                    BatchKind::Glyphs => (self.pipelines.glyph, frame.glyphs.buffer),
                };
                device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
                device.cmd_bind_vertex_buffers(cmd, 0, &[buffer], &[0]);
                device.cmd_draw(cmd, 4, batch.count, 0, batch.start);
            }
            device.cmd_end_rendering(cmd);
        }
        image_barrier(
            device,
            cmd,
            image,
            (
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
                vk::AccessFlags2::COLOR_ATTACHMENT_WRITE,
            ),
            (
                vk::ImageLayout::PRESENT_SRC_KHR,
                vk::PipelineStageFlags2::NONE,
                vk::AccessFlags2::NONE,
            ),
        );
    }

    fn recreate_swapchain(&mut self) -> Result<(), Error> {
        unsafe { self.gpu.device.device_wait_idle()? };
        let replacement =
            Swapchain::new(&self.gpu, self.surface, self.size, self.swapchain.handle)?;
        let mut old = std::mem::replace(&mut self.swapchain, replacement);
        old.destroy(&self.gpu);
        self.stale = false;
        Ok(())
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        let gpu = &self.gpu;
        unsafe {
            let _ = gpu.device.device_wait_idle();
            for frame in &mut self.frames {
                frame.destroy(gpu);
            }
            gpu.device
                .destroy_descriptor_pool(self.descriptor_pool, None);
            self.atlas.destroy(gpu);
            self.pipelines.destroy(gpu);
            self.swapchain.destroy(gpu);
            gpu.surface_fns.destroy_surface(self.surface, None);
            gpu.device.destroy_device(None);
            gpu.instance.destroy_instance(None);
        }
    }
}

fn descriptors(
    gpu: &Gpu,
    pipelines: &Pipelines,
    atlas: &AtlasTexture,
) -> Result<(vk::DescriptorPool, vk::DescriptorSet), Error> {
    let sizes = [
        vk::DescriptorPoolSize {
            ty: vk::DescriptorType::SAMPLED_IMAGE,
            descriptor_count: 1,
        },
        vk::DescriptorPoolSize {
            ty: vk::DescriptorType::SAMPLER,
            descriptor_count: 1,
        },
    ];
    let pool = unsafe {
        gpu.device.create_descriptor_pool(
            &vk::DescriptorPoolCreateInfo::default()
                .max_sets(1)
                .pool_sizes(&sizes),
            None,
        )?
    };
    let layouts = [pipelines.set_layout];
    let set = unsafe {
        gpu.device.allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(pool)
                .set_layouts(&layouts),
        )?[0]
    };
    let image = [vk::DescriptorImageInfo::default()
        .image_view(atlas.view)
        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
    let sampler = [vk::DescriptorImageInfo::default().sampler(atlas.sampler)];
    let writes = [
        vk::WriteDescriptorSet::default()
            .dst_set(set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
            .image_info(&image),
        vk::WriteDescriptorSet::default()
            .dst_set(set)
            .dst_binding(1)
            .descriptor_type(vk::DescriptorType::SAMPLER)
            .image_info(&sampler),
    ];
    unsafe { gpu.device.update_descriptor_sets(&writes, &[]) };
    Ok((pool, set))
}

fn image_barrier(
    device: &ash::Device,
    cmd: vk::CommandBuffer,
    image: vk::Image,
    from: (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2),
    to: (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2),
) {
    let barrier = [vk::ImageMemoryBarrier2::default()
        .src_stage_mask(from.1)
        .src_access_mask(from.2)
        .dst_stage_mask(to.1)
        .dst_access_mask(to.2)
        .old_layout(from.0)
        .new_layout(to.0)
        .image(image)
        .subresource_range(color_range())];
    unsafe {
        device.cmd_pipeline_barrier2(
            cmd,
            &vk::DependencyInfo::default().image_memory_barriers(&barrier),
        )
    };
}
