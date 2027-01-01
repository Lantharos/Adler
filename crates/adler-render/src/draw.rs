use adler_scene::{BatchKind, DisplayList, Region, Rounding};
use ash::vk;

use crate::atlas::AtlasTexture;
use crate::frame::Frame;
use crate::gpu::{Gpu, color_range};
use crate::pipelines::{CONSTANT_STAGES, FRAME_CONSTANTS_SIZE, JOIN_OFFSET, Pipelines};
use crate::present::Target;
use crate::textures::Textures;

type Access = (
    vk::ImageLayout,
    vk::PipelineStageFlags2,
    vk::AccessFlags2,
    u32,
);

#[derive(Clone, Copy, PartialEq, Eq)]
enum BoundTexture {
    Atlas,
    Image(u64),
}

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
    pub(crate) fn record(&self, list: &DisplayList, regions: &[Region], clear: [f32; 4]) {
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
            if let Some(join) = &list.join {
                device.cmd_push_constants(
                    cmd,
                    self.pipelines.layout,
                    CONSTANT_STAGES,
                    JOIN_OFFSET,
                    bytemuck::bytes_of(join),
                );
            }
            let mut rounding = None;
            let mut last_scissor = None;
            let mut last_pipeline = None;
            let mut last_buffer = None;
            let mut bound = None;
            for &region in regions {
                device.cmd_begin_rendering(
                    cmd,
                    &vk::RenderingInfo::default()
                        .render_area(scissor(region))
                        .layer_count(1)
                        .color_attachments(&attachments),
                );
                for batch in &list.batches {
                    let visible = region.intersect(batch.clip);
                    if visible.is_empty() {
                        continue;
                    }
                    if last_scissor != Some(visible) {
                        device.cmd_set_scissor(cmd, 0, &[scissor(visible)]);
                        last_scissor = Some(visible);
                    }
                    if rounding != Some(batch.rounding) {
                        self.round(batch.rounding);
                        rounding = Some(batch.rounding);
                    }
                    let (pipeline, buffer) = match batch.kind {
                        BatchKind::Quads => (self.pipelines.quad, self.frame.quads.buffer),
                        BatchKind::Curves => (self.pipelines.curve, self.frame.curves.buffer),
                        BatchKind::Glyphs => {
                            if bound != Some(BoundTexture::Atlas) {
                                self.bind(self.atlas.view, self.atlas.sampler);
                                bound = Some(BoundTexture::Atlas);
                            }
                            (self.pipelines.glyph, self.frame.glyphs.buffer)
                        }
                        BatchKind::Image(id) => {
                            if bound != Some(BoundTexture::Image(id)) {
                                let Some(view) = self.textures.view(id) else {
                                    continue;
                                };
                                self.bind(view, self.textures.sampler);
                                bound = Some(BoundTexture::Image(id));
                            }
                            (self.pipelines.image, self.frame.images.buffer)
                        }
                    };
                    if last_pipeline != Some(pipeline) {
                        device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
                        last_pipeline = Some(pipeline);
                    }
                    if last_buffer != Some(buffer) {
                        device.cmd_bind_vertex_buffers(cmd, 0, &[buffer], &[0]);
                        last_buffer = Some(buffer);
                    }
                    device.cmd_draw(cmd, 4, batch.count, 0, batch.start);
                }
                device.cmd_end_rendering(cmd);
            }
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
