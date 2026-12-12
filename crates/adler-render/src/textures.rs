use std::collections::HashMap;

use adler_scene::Image;
use ash::vk;

use crate::Error;
use crate::buffer::HostBuffer;
use crate::gpu::{Gpu, color_range};

const KEEP_UNUSED_FRAMES: u64 = 4;

struct Texture {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    last_used: u64,
}

impl Texture {
    fn destroy(&self, gpu: &Gpu) {
        unsafe {
            gpu.device.destroy_image_view(self.view, None);
            gpu.device.destroy_image(self.image, None);
            gpu.device.free_memory(self.memory, None);
        }
    }
}

pub(crate) struct Textures {
    textures: HashMap<u64, Texture>,
    uploads: Vec<(usize, HostBuffer)>,
    pub(crate) sampler: vk::Sampler,
    frame: u64,
}

impl Textures {
    pub(crate) fn new(gpu: &Gpu) -> Result<Self, Error> {
        let sampler = unsafe {
            gpu.device.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                None,
            )?
        };
        Ok(Self {
            textures: HashMap::new(),
            uploads: Vec::new(),
            sampler,
            frame: 0,
        })
    }

    pub(crate) fn view(&self, id: u64) -> vk::ImageView {
        self.textures[&id].view
    }

    pub(crate) fn frame_reused(&mut self, gpu: &Gpu, slot: usize) {
        self.uploads.retain_mut(|(owner, buffer)| {
            let done = *owner == slot;
            if done {
                buffer.destroy(gpu);
            }
            !done
        });
    }

    pub(crate) fn prepare(
        &mut self,
        gpu: &Gpu,
        cmd: vk::CommandBuffer,
        slot: usize,
        images: &[Image],
    ) -> Result<(), Error> {
        self.frame += 1;
        for image in images {
            if let Some(texture) = self.textures.get_mut(&image.id) {
                texture.last_used = self.frame;
                continue;
            }
            let texture = self.upload(gpu, cmd, slot, image)?;
            self.textures.insert(image.id, texture);
        }
        let frame = self.frame;
        self.textures.retain(|_, texture| {
            let keep = frame - texture.last_used < KEEP_UNUSED_FRAMES;
            if !keep {
                texture.destroy(gpu);
            }
            keep
        });
        Ok(())
    }

    fn upload(
        &mut self,
        gpu: &Gpu,
        cmd: vk::CommandBuffer,
        slot: usize,
        picture: &Image,
    ) -> Result<Texture, Error> {
        let device = &gpu.device;
        let format = vk::Format::R8G8B8A8_UNORM;
        let extent = vk::Extent3D {
            width: picture.width,
            height: picture.height,
            depth: 1,
        };
        let image = unsafe {
            device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(format)
                    .extent(extent)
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
        let memory = unsafe {
            device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(
                        gpu.memory_type(requirements, vk::MemoryPropertyFlags::DEVICE_LOCAL)?,
                    ),
                None,
            )?
        };
        unsafe { device.bind_image_memory(image, memory, 0)? };
        let view = unsafe {
            device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(format)
                    .subresource_range(color_range()),
                None,
            )?
        };
        let mut staging = HostBuffer::new(
            gpu,
            picture.pixels.len() as u64,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )?;
        staging.write_at(0, &picture.pixels);
        let barrier = |from: vk::ImageLayout,
                       to: vk::ImageLayout,
                       stages: [vk::PipelineStageFlags2; 2],
                       access: [vk::AccessFlags2; 2]| {
            let barrier = [vk::ImageMemoryBarrier2::default()
                .src_stage_mask(stages[0])
                .src_access_mask(access[0])
                .dst_stage_mask(stages[1])
                .dst_access_mask(access[1])
                .old_layout(from)
                .new_layout(to)
                .image(image)
                .subresource_range(color_range())];
            unsafe {
                device.cmd_pipeline_barrier2(
                    cmd,
                    &vk::DependencyInfo::default().image_memory_barriers(&barrier),
                )
            };
        };
        barrier(
            vk::ImageLayout::UNDEFINED,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            [vk::PipelineStageFlags2::NONE, vk::PipelineStageFlags2::COPY],
            [vk::AccessFlags2::NONE, vk::AccessFlags2::TRANSFER_WRITE],
        );
        unsafe {
            device.cmd_copy_buffer_to_image(
                cmd,
                staging.buffer,
                image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[vk::BufferImageCopy::default()
                    .image_subresource(
                        vk::ImageSubresourceLayers::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .layer_count(1),
                    )
                    .image_extent(extent)],
            );
        }
        barrier(
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            [
                vk::PipelineStageFlags2::COPY,
                vk::PipelineStageFlags2::FRAGMENT_SHADER,
            ],
            [
                vk::AccessFlags2::TRANSFER_WRITE,
                vk::AccessFlags2::SHADER_SAMPLED_READ,
            ],
        );
        self.uploads.push((slot, staging));
        Ok(Texture {
            image,
            memory,
            view,
            last_used: self.frame,
        })
    }

    pub(crate) fn destroy(&mut self, gpu: &Gpu) {
        for texture in self.textures.values() {
            texture.destroy(gpu);
        }
        for (_, buffer) in &mut self.uploads {
            buffer.destroy(gpu);
        }
        unsafe { gpu.device.destroy_sampler(self.sampler, None) };
    }
}
