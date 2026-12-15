use adler_scene::{BatchKind, DisplayList, Region, Rounding};
use ash::vk;

use crate::atlas::AtlasTexture;
use crate::frame::Frame;
use crate::gpu::{Gpu, color_range};
use crate::pipelines::{CONSTANT_STAGES, FRAME_CONSTANTS_SIZE, Pipelines};
use crate::present::Target;
use crate::textures::Textures;

type Access = (
    vk::ImageLayout,
    vk::PipelineStageFlags2,
    vk::AccessFlags2,
    u32,
);

pub(crate) struct Draw<'a> {
    pub(crate) gpu: &'a Gpu,
    pub(crate) pipelines: &'a Pipelines,
    pub(crate) atlas: &'a AtlasTexture,
    pub(crate) textures: &'a Textures,
    pub(crate) frame: &'a Frame,
    pub(crate) target: &'a Target,
    pub(crate) size: (u32, u32),
}

impl Draw<'_> {
    pub(crate) fn record(&self, list: &DisplayList, region: Region, clear: [f32; 4]) {
        let device = &self.gpu.device;
        let cmd = self.frame.cmd;
        let attachment = |family| {
            (
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
                vk::AccessFlags2::COLOR_ATTACHMENT_READ | vk::AccessFlags2::COLOR_ATTACHMENT_WRITE,
                family,
            )
        };
        let shared = (
            vk::ImageLayout::GENERAL,
            vk::PipelineStageFlags2::NONE,
            vk::AccessFlags2::NONE,
            vk::QUEUE_FAMILY_FOREIGN_EXT,
        );
        if self.target.rendered.is_some() {
            self.barrier(shared, attachment(self.gpu.family));
        } else {
            let fresh = (
                vk::ImageLayout::UNDEFINED,
                shared.1,
                shared.2,
                vk::QUEUE_FAMILY_IGNORED,
            );
            self.barrier(fresh, attachment(vk::QUEUE_FAMILY_IGNORED));
        }

        let area = scissor(region);
        let attachments = [vk::RenderingAttachmentInfo::default()
            .image_view(self.target.view)
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .clear_value(vk::ClearValue {
                color: vk::ClearColorValue { float32: clear },
            })];
        let (width, height) = (self.size.0 as f32, self.size.1 as f32);
        let atlas = self.atlas.size as f32;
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
                    width,
                    height,
                    min_depth: 0.0,
                    max_depth: 1.0,
                }],
            );
            device.cmd_push_constants(
                cmd,
                self.pipelines.layout,
                CONSTANT_STAGES,
                0,
                bytemuck::cast_slice(&[width, height, atlas, atlas]),
            );
            let mut rounding = None;
            let mut atlas_bound = false;
            for batch in &list.batches {
                let visible = region.intersect(batch.clip);
                if visible.is_empty() {
                    continue;
                }
                device.cmd_set_scissor(cmd, 0, &[scissor(visible)]);
                if rounding != Some(batch.rounding) {
                    self.round(batch.rounding);
                    rounding = Some(batch.rounding);
                }
                let (pipeline, buffer) = match batch.kind {
                    BatchKind::Quads => (self.pipelines.quad, self.frame.quads.buffer),
                    BatchKind::Glyphs => {
                        if !atlas_bound {
                            self.bind(self.atlas.view, self.atlas.sampler);
                            atlas_bound = true;
                        }
                        (self.pipelines.glyph, self.frame.glyphs.buffer)
                    }
                    BatchKind::Image(id) => {
                        self.bind(self.textures.view(id), self.textures.sampler);
                        atlas_bound = false;
                        (self.pipelines.image, self.frame.images.buffer)
                    }
                };
                device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
                device.cmd_bind_vertex_buffers(cmd, 0, &[buffer], &[0]);
                device.cmd_draw(cmd, 4, batch.count, 0, batch.start);
            }
            device.cmd_end_rendering(cmd);
        }
        self.barrier(attachment(self.gpu.family), shared);
    }

    fn round(&self, rounding: Rounding) {
        unsafe {
            self.gpu.device.cmd_push_constants(
                self.frame.cmd,
                self.pipelines.layout,
                CONSTANT_STAGES,
                FRAME_CONSTANTS_SIZE,
                bytemuck::bytes_of(&rounding),
            )
        };
    }

    fn bind(&self, view: vk::ImageView, sampler: vk::Sampler) {
        let image = [vk::DescriptorImageInfo::default()
            .image_view(view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let sampler = [vk::DescriptorImageInfo::default().sampler(sampler)];
        unsafe {
            self.gpu.device.cmd_push_descriptor_set(
                self.frame.cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipelines.layout,
                0,
                &[
                    vk::WriteDescriptorSet::default()
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&image),
                    vk::WriteDescriptorSet::default()
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&sampler),
                ],
            )
        };
    }

    fn barrier(&self, from: Access, to: Access) {
        let barrier = [vk::ImageMemoryBarrier2::default()
            .src_stage_mask(from.1)
            .src_access_mask(from.2)
            .dst_stage_mask(to.1)
            .dst_access_mask(to.2)
            .old_layout(from.0)
            .new_layout(to.0)
            .src_queue_family_index(from.3)
            .dst_queue_family_index(to.3)
            .image(self.target.image)
            .subresource_range(color_range())];
        unsafe {
            self.gpu.device.cmd_pipeline_barrier2(
                self.frame.cmd,
                &vk::DependencyInfo::default().image_memory_barriers(&barrier),
            )
        };
    }
}

fn scissor(region: Region) -> vk::Rect2D {
    vk::Rect2D {
        offset: vk::Offset2D {
            x: region.x0,
            y: region.y0,
        },
        extent: vk::Extent2D {
            width: region.width(),
            height: region.height(),
        },
    }
}
