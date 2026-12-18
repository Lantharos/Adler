use std::collections::HashMap;
use std::sync::{Arc, Weak};

use adler_scene::{Canvas, Image, Region};
use ash::vk;

use crate::Error;
use crate::buffer::HostBuffer;
use crate::gpu::Gpu;

const WARM_BYTES: u64 = 8 * 1024 * 1024;
const KEEP_UNUSED_FRAMES: u64 = 4;

struct Texture {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    last_used: u64,
    size: u64,
    source: Option<Weak<[u8]>>,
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
                    .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                    .max_lod(vk::LOD_CLAMP_NONE)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                None,
            )?
        };
        Ok(Self {
            textures: HashMap::new(),
            sampler,
            frame: 0,
        })
    }

    pub(crate) fn view(&self, id: u64) -> vk::ImageView {
        self.textures[&id].view
    }

    pub(crate) fn prepare(
        &mut self,
        gpu: &Gpu,
        cmd: vk::CommandBuffer,
        staging: &mut HostBuffer,
        images: &[Image],
    ) -> Result<(), Error> {
        self.frame += 1;
        let mut pending: Vec<&Image> = Vec::new();
        for image in images {
            if let Some(texture) = self.textures.get_mut(&image.id) {
                texture.last_used = self.frame;
                continue;
            }
            if image.width == 0 || image.height == 0 || image.pixels.is_empty() {
                continue;
            }
            if !pending.iter().any(|queued| queued.id == image.id) {
                pending.push(image);
            }
        }
        if !pending.is_empty() {
            let total: u64 = pending.iter().map(|image| image.pixels.len() as u64).sum();
            staging.reserve(gpu, total)?;
            let mut offset = 0usize;
            for picture in pending {
                staging.write_at(offset, &picture.pixels);
                let texture = self.upload(gpu, cmd, (staging.buffer, offset as u64), picture)?;
                self.textures.insert(picture.id, texture);
                offset += picture.pixels.len();
            }
        }
        let frame = self.frame;
        let mut available = WARM_BYTES;
        self.textures.retain(|_, texture| {
            if frame - texture.last_used < KEEP_UNUSED_FRAMES {
                return true;
            }
            if texture.size <= available
                && texture
                    .source
                    .as_ref()
                    .is_some_and(|source| source.strong_count() > 0)
            {
                available -= texture.size;
                return true;
            }
            texture.destroy(gpu);
            false
        });
        Ok(())
    }

    pub(crate) fn paint(
        &mut self,
        gpu: &Gpu,
        cmd: vk::CommandBuffer,
        staging: &mut HostBuffer,
        canvases: &[Canvas],
    ) -> Result<(), Error> {
        let mut changes = Vec::new();
        for canvas in canvases {
            let fresh = !self.textures.contains_key(&canvas.id);
            if fresh {
                let texture = self.allocate(gpu, canvas.width, canvas.height, 1)?;
                self.textures.insert(canvas.id, texture);
            }
            let texture = self.textures.get_mut(&canvas.id).expect("allocated above");
            texture.last_used = self.frame;
            if let Some((region, pixels)) = canvas.take_changed(fresh) {
                changes.push((texture.image, fresh, region, pixels));
            }
        }
        staging.reserve(
            gpu,
            changes.iter().map(|change| change.3.len() as u64).sum(),
        )?;
        let mut offset = 0;
        for (image, fresh, region, pixels) in changes {
            staging.write_at(offset, &pixels);
            let from = if fresh {
                vk::ImageLayout::UNDEFINED
            } else {
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
            };
            copy_into(
                gpu,
                cmd,
                (staging.buffer, offset as u64),
                image,
                region,
                from,
            );
            offset += pixels.len();
        }
        Ok(())
    }

    fn allocate(&self, gpu: &Gpu, width: u32, height: u32, levels: u32) -> Result<Texture, Error> {
        let device = &gpu.device;
        let format = vk::Format::R8G8B8A8_UNORM;
        let extent = vk::Extent3D {
            width,
            height,
            depth: 1,
        };
        let mut usage = vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST;
        if levels > 1 {
            usage |= vk::ImageUsageFlags::TRANSFER_SRC;
        }
        let image = unsafe {
            device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(format)
                    .extent(extent)
                    .mip_levels(levels)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(usage)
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
                        .format(format)
                        .subresource_range(mip_range(0, levels)),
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
        Ok(Texture {
            image,
            memory,
            view,
            last_used: self.frame,
            size: requirements.size,
            source: None,
        })
    }

    fn upload(
        &mut self,
        gpu: &Gpu,
        cmd: vk::CommandBuffer,
        (staging_buffer, staging_offset): (vk::Buffer, u64),
        picture: &Image,
    ) -> Result<Texture, Error> {
        let device = &gpu.device;
        let extent = vk::Extent3D {
            width: picture.width,
            height: picture.height,
            depth: 1,
        };
        let levels = picture.width.max(picture.height).max(1).ilog2() + 1;
        let mut texture = self.allocate(gpu, picture.width, picture.height, levels)?;
        texture.source = Some(Arc::downgrade(&picture.pixels));
        let image = texture.image;
        let barrier = |range: vk::ImageSubresourceRange,
                       from: vk::ImageLayout,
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
                .subresource_range(range)];
            unsafe {
                device.cmd_pipeline_barrier2(
                    cmd,
                    &vk::DependencyInfo::default().image_memory_barriers(&barrier),
                )
            };
        };
        barrier(
            mip_range(0, levels),
            vk::ImageLayout::UNDEFINED,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            [vk::PipelineStageFlags2::NONE, vk::PipelineStageFlags2::COPY],
            [vk::AccessFlags2::NONE, vk::AccessFlags2::TRANSFER_WRITE],
        );
        unsafe {
            device.cmd_copy_buffer_to_image(
                cmd,
                staging_buffer,
                image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[vk::BufferImageCopy::default()
                    .buffer_offset(staging_offset)
                    .image_subresource(mip_layers(0))
                    .image_extent(extent)],
            );
        }
        let mut size = [picture.width as i32, picture.height as i32];
        for level in 1..levels {
            barrier(
                mip_range(level - 1, 1),
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                [vk::PipelineStageFlags2::TRANSFER; 2],
                [
                    vk::AccessFlags2::TRANSFER_WRITE,
                    vk::AccessFlags2::TRANSFER_READ,
                ],
            );
            let next = [(size[0] / 2).max(1), (size[1] / 2).max(1)];
            unsafe {
                device.cmd_blit_image(
                    cmd,
                    image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[vk::ImageBlit::default()
                        .src_subresource(mip_layers(level - 1))
                        .src_offsets(corners(size))
                        .dst_subresource(mip_layers(level))
                        .dst_offsets(corners(next))],
                    vk::Filter::LINEAR,
                );
            }
            size = next;
        }
        if levels > 1 {
            barrier(
                mip_range(0, levels - 1),
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                [
                    vk::PipelineStageFlags2::TRANSFER,
                    vk::PipelineStageFlags2::FRAGMENT_SHADER,
                ],
                [
                    vk::AccessFlags2::TRANSFER_READ,
                    vk::AccessFlags2::SHADER_SAMPLED_READ,
                ],
            );
        }
        barrier(
            mip_range(levels - 1, 1),
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            [
                vk::PipelineStageFlags2::TRANSFER,
                vk::PipelineStageFlags2::FRAGMENT_SHADER,
            ],
            [
                vk::AccessFlags2::TRANSFER_WRITE,
                vk::AccessFlags2::SHADER_SAMPLED_READ,
            ],
        );
        Ok(texture)
    }

    pub(crate) fn destroy(&mut self, gpu: &Gpu) {
        for texture in self.textures.values() {
            texture.destroy(gpu);
        }
        unsafe { gpu.device.destroy_sampler(self.sampler, None) };
    }
}

fn mip_range(base: u32, count: u32) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: base,
        level_count: count,
        base_array_layer: 0,
        layer_count: 1,
    }
}

fn mip_layers(level: u32) -> vk::ImageSubresourceLayers {
    vk::ImageSubresourceLayers::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .mip_level(level)
        .layer_count(1)
}

fn corners([width, height]: [i32; 2]) -> [vk::Offset3D; 2] {
    [
        vk::Offset3D::default(),
        vk::Offset3D {
            x: width,
            y: height,
            z: 1,
        },
    ]
}

fn copy_into(
    gpu: &Gpu,
    cmd: vk::CommandBuffer,
    (buffer, offset): (vk::Buffer, u64),
    image: vk::Image,
    region: Region,
    from: vk::ImageLayout,
) {
    let device = &gpu.device;
    let barrier = |old: vk::ImageLayout,
                   new: vk::ImageLayout,
                   stages: [vk::PipelineStageFlags2; 2],
                   access: [vk::AccessFlags2; 2]| {
        let barrier = [vk::ImageMemoryBarrier2::default()
            .src_stage_mask(stages[0])
            .src_access_mask(access[0])
            .dst_stage_mask(stages[1])
            .dst_access_mask(access[1])
            .old_layout(old)
            .new_layout(new)
            .image(image)
            .subresource_range(mip_range(0, 1))];
        unsafe {
            device.cmd_pipeline_barrier2(
                cmd,
                &vk::DependencyInfo::default().image_memory_barriers(&barrier),
            )
        };
    };
    let (src_stage, src_access) = if from == vk::ImageLayout::UNDEFINED {
        (vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE)
    } else {
        (
            vk::PipelineStageFlags2::FRAGMENT_SHADER,
            vk::AccessFlags2::SHADER_SAMPLED_READ,
        )
    };
    barrier(
        from,
        vk::ImageLayout::TRANSFER_DST_OPTIMAL,
        [src_stage, vk::PipelineStageFlags2::COPY],
        [src_access, vk::AccessFlags2::TRANSFER_WRITE],
    );
    unsafe {
        device.cmd_copy_buffer_to_image(
            cmd,
            buffer,
            image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &[vk::BufferImageCopy::default()
                .buffer_offset(offset)
                .image_subresource(mip_layers(0))
                .image_offset(vk::Offset3D {
                    x: region.x0,
                    y: region.y0,
                    z: 0,
                })
                .image_extent(vk::Extent3D {
                    width: region.width(),
                    height: region.height(),
                    depth: 1,
                })],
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
}
