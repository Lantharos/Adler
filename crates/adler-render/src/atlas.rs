use adler_text::GlyphAtlas;
use ash::vk;

use crate::Error;
use crate::buffer::Staging;
use crate::gpu::Gpu;
use crate::gpu::color_range;

pub(crate) struct AtlasTexture {
    image: vk::Image,
    memory: vk::DeviceMemory,
    pub(crate) view: vk::ImageView,
    pub(crate) sampler: vk::Sampler,
    pub(crate) size: u32,
    ready: bool,
}

impl AtlasTexture {
    pub(crate) fn new(gpu: &Gpu, size: u32) -> Result<Self, Error> {
        let device = &gpu.device;
        let image = unsafe {
            device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(vk::Format::R8_UNORM)
                    .extent(vk::Extent3D {
                        width: size,
                        height: size,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
                    .initial_layout(vk::ImageLayout::UNDEFINED),
                None,
            )?
        };
        let requirements = unsafe { device.get_image_memory_requirements(image) };
        let memory_type = match gpu.memory_type(requirements, vk::MemoryPropertyFlags::DEVICE_LOCAL)
        {
            Ok(memory_type) => memory_type,
            Err(error) => {
                unsafe { device.destroy_image(image, None) };
                return Err(error);
            }
        };
        let memory = match unsafe {
            device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(memory_type),
                None,
            )
        } {
            Ok(memory) => memory,
            Err(error) => {
                unsafe { device.destroy_image(image, None) };
                return Err(error.into());
            }
        };
        let view =
            match unsafe { device.bind_image_memory(image, memory, 0) }.and_then(|()| unsafe {
                device.create_image_view(
                    &vk::ImageViewCreateInfo::default()
                        .image(image)
                        .view_type(vk::ImageViewType::TYPE_2D)
                        .format(vk::Format::R8_UNORM)
                        .subresource_range(color_range()),
                    None,
                )
            }) {
                Ok(view) => view,
                Err(error) => {
                    unsafe {
                        device.destroy_image(image, None);
                        device.free_memory(memory, None);
                    }
                    return Err(error.into());
                }
            };
        let sampler = match unsafe {
            device.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_BORDER)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_BORDER),
                None,
            )
        } {
            Ok(sampler) => sampler,
            Err(error) => {
                unsafe {
                    device.destroy_image_view(view, None);
                    device.destroy_image(image, None);
                    device.free_memory(memory, None);
                }
                return Err(error.into());
            }
        };
        Ok(Self {
            image,
            memory,
            view,
            sampler,
            size,
            ready: false,
        })
    }

    pub(crate) fn record_upload(
        &mut self,
        gpu: &Gpu,
        cmd: vk::CommandBuffer,
        staging: &mut Staging,
        atlas: &mut GlyphAtlas,
    ) -> Result<(), Error> {
        let dirty = atlas.dirty();
        if self.ready && dirty.is_none() {
            return Ok(());
        }
        let bytes = dirty.map_or(0, |rect| u64::from(rect.width) * u64::from(rect.height));
        let staging = staging.holding(gpu, bytes)?;
        let dirty = atlas.take_dirty();
        let from = if self.ready {
            (
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::PipelineStageFlags2::FRAGMENT_SHADER,
                vk::AccessFlags2::SHADER_SAMPLED_READ,
            )
        } else {
            (
                vk::ImageLayout::UNDEFINED,
                vk::PipelineStageFlags2::NONE,
                vk::AccessFlags2::NONE,
            )
        };
        self.transition(
            gpu,
            cmd,
            from,
            (
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                vk::PipelineStageFlags2::COPY,
                vk::AccessFlags2::TRANSFER_WRITE,
            ),
        );
        if let Some(rect) = dirty {
            let pixels = atlas.pixels();
            let width = rect.width as usize;
            for row in 0..rect.height as usize {
                let start = (rect.y as usize + row) * self.size as usize + rect.x as usize;
                staging.write_at(row * width, &pixels[start..start + width]);
            }
            let region = vk::BufferImageCopy::default()
                .buffer_row_length(rect.width)
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .layer_count(1),
                )
                .image_offset(vk::Offset3D {
                    x: rect.x as i32,
                    y: rect.y as i32,
                    z: 0,
                })
                .image_extent(vk::Extent3D {
                    width: rect.width,
                    height: rect.height,
                    depth: 1,
                });
            unsafe {
                gpu.device.cmd_copy_buffer_to_image(
                    cmd,
                    staging.buffer,
                    self.image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[region],
                );
            }
        }
        self.transition(
            gpu,
            cmd,
            (
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                vk::PipelineStageFlags2::COPY,
                vk::AccessFlags2::TRANSFER_WRITE,
            ),
            (
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::PipelineStageFlags2::FRAGMENT_SHADER,
                vk::AccessFlags2::SHADER_SAMPLED_READ,
            ),
        );
        self.ready = true;
        Ok(())
    }

    fn transition(
        &self,
        gpu: &Gpu,
        cmd: vk::CommandBuffer,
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
            .image(self.image)
            .subresource_range(color_range())];
        unsafe {
            gpu.device.cmd_pipeline_barrier2(
                cmd,
                &vk::DependencyInfo::default().image_memory_barriers(&barrier),
            );
        }
    }

    pub(crate) fn destroy(&self, gpu: &Gpu) {
        unsafe {
            gpu.device.destroy_sampler(self.sampler, None);
            gpu.device.destroy_image_view(self.view, None);
            gpu.device.destroy_image(self.image, None);
            gpu.device.free_memory(self.memory, None);
        }
    }
}
