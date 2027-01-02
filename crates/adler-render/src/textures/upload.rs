use std::sync::Arc;

use adler_scene::{Image, Region};
use ash::vk;

use super::{Look, Source, Texture, Textures};
use crate::Error;
use crate::gpu::Gpu;

impl Textures {
    pub(super) fn upload(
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
}

pub(super) fn mip_range(base: u32, count: u32) -> vk::ImageSubresourceRange {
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

pub(super) fn copy_into(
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
