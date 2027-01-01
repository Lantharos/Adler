mod screens;

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use adler_scene::{DisplayList, Image, Region, WeakCanvas, WeakScreenBuffer};
use ash::vk;

use crate::Error;
use crate::buffer::Staging;
use crate::frame::Submits;
use crate::gpu::Gpu;
use screens::Mapping;

const BUDGET_BYTES: u64 = 64 * 1024 * 1024;

enum Source {
    Image(Weak<[u8]>),
    Canvas(WeakCanvas),
    Screen(WeakScreenBuffer, Option<Mapping>),
}

impl Source {
    fn gone(&self) -> bool {
        match self {
            Self::Image(pixels) => pixels.strong_count() == 0,
            Self::Canvas(canvas) => canvas.gone(),
            Self::Screen(screen, _) => screen.gone(),
        }
    }
}

struct Texture {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    last_used: u64,
    size: u64,
    source: Source,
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

/// How the bytes of a picture turn into colours.
#[derive(Clone, Copy)]
struct Look {
    format: vk::Format,
    channels: vk::ComponentMapping,
}

impl Look {
    const PLAIN: Self = Self {
        format: vk::Format::R8G8B8A8_UNORM,
        channels: vk::ComponentMapping {
            r: vk::ComponentSwizzle::IDENTITY,
            g: vk::ComponentSwizzle::IDENTITY,
            b: vk::ComponentSwizzle::IDENTITY,
            a: vk::ComponentSwizzle::IDENTITY,
        },
    };
}

pub(crate) struct Textures {
    textures: HashMap<u64, Texture>,
    pub(crate) sampler: vk::Sampler,
    submit: u64,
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
            submit: 0,
        })
    }

    pub(crate) fn view(&self, id: u64) -> Option<vk::ImageView> {
        self.textures.get(&id).map(|texture| texture.view)
    }

    pub(crate) fn prepare(
        &mut self,
        gpu: &Gpu,
        cmd: vk::CommandBuffer,
        staging: &mut Staging,
        list: &DisplayList,
        submits: Submits,
    ) -> Result<(), Error> {
        self.submit = submits.current;
        let mut pending: Vec<&Image> = Vec::new();
        for image in &list.textures {
            if let Some(texture) = self.textures.get_mut(&image.id) {
                texture.last_used = self.submit;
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
            let staging = staging.holding(gpu, total)?;
            let mut offset = 0usize;
            for picture in pending {
                staging.write_at(offset, &picture.pixels);
                let texture = self.upload(gpu, cmd, (staging.buffer, offset as u64), picture)?;
                self.textures.insert(picture.id, texture);
                offset += picture.pixels.len();
            }
        }
        let canvases = list.canvases.iter().map(|canvas| canvas.id);
        let screens = list.screens.iter().map(|screen| screen.id());
        for id in canvases.chain(screens) {
            if let Some(texture) = self.textures.get_mut(&id) {
                texture.last_used = self.submit;
            }
        }
        self.make_room(gpu, submits.finished);
        Ok(())
    }

    fn make_room(&mut self, gpu: &Gpu, finished: u64) {
        let mut held = 0;
        let mut idle = Vec::new();
        self.textures.retain(|&id, texture| {
            let used = texture.last_used > finished;
            if !used && texture.source.gone() {
                texture.destroy(gpu);
                return false;
            }
            held += texture.size;
            if !used {
                idle.push((texture.last_used, id));
            }
            true
        });
        if held <= BUDGET_BYTES {
            return;
        }
        idle.sort_unstable();
        for (_, id) in idle {
            if held <= BUDGET_BYTES {
                return;
            }
            if let Some(texture) = self.textures.remove(&id) {
                held -= texture.size;
                texture.destroy(gpu);
            }
        }
    }

    pub(crate) fn paint(
        &mut self,
        gpu: &Gpu,
        cmd: vk::CommandBuffer,
        staging: &mut Staging,
        list: &DisplayList,
    ) -> Result<(), Error> {
        let mut changes = Vec::new();
        for canvas in &list.canvases {
            let fresh = !self.textures.contains_key(&canvas.id);
            if fresh {
                let source = Source::Canvas(canvas.downgrade());
                let size = (canvas.width, canvas.height);
                let texture = self.allocate(gpu, size, 1, Look::PLAIN, source)?;
                self.textures.insert(canvas.id, texture);
            }
            let texture = self.textures.get_mut(&canvas.id).expect("allocated above");
            if let Some((region, pixels)) = canvas.take_changed(fresh) {
                changes.push((texture.image, fresh, region, pixels));
            }
        }
        let bytes = changes.iter().map(|change| change.3.len() as u64).sum();
        let staging = staging.holding(gpu, bytes)?;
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

    fn allocate(
        &self,
        gpu: &Gpu,
        (width, height): (u32, u32),
        levels: u32,
        look: Look,
        source: Source,
    ) -> Result<Texture, Error> {
        let device = &gpu.device;
        let format = look.format;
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
                        .components(look.channels)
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
            last_used: self.submit,
            size: requirements.size,
            source,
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
        let source = Source::Image(Arc::downgrade(&picture.pixels));
        let size = (picture.width, picture.height);
        let texture = self.allocate(gpu, size, levels, Look::PLAIN, source)?;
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
            [
                vk::PipelineStageFlags2::NONE,
                vk::PipelineStageFlags2::TRANSFER,
            ],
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
