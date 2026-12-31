use std::io::Cursor;
use std::mem::size_of;

use adler_scene::{Curve, GlyphQuad, ImageQuad, PopupJoin, Quad, Rounding};
use ash::vk;
use ash::vk::TaggedStructure;

use crate::Error;
use crate::gpu::Gpu;

const QUAD_SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/quad.spv"));
const GLYPH_SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/glyph.spv"));
const IMAGE_SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/image.spv"));
const CURVE_SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/curve.spv"));

pub(crate) const FRAME_CONSTANTS_SIZE: u32 = 16;
pub(crate) const JOIN_OFFSET: u32 = FRAME_CONSTANTS_SIZE + size_of::<Rounding>() as u32;
pub(crate) const CONSTANT_STAGES: vk::ShaderStageFlags = vk::ShaderStageFlags::from_raw(
    vk::ShaderStageFlags::VERTEX.as_raw() | vk::ShaderStageFlags::FRAGMENT.as_raw(),
);

pub(crate) struct Pipelines {
    set_layout: vk::DescriptorSetLayout,
    pub(crate) layout: vk::PipelineLayout,
    pub(crate) quad: vk::Pipeline,
    pub(crate) glyph: vk::Pipeline,
    pub(crate) image: vk::Pipeline,
    pub(crate) curve: vk::Pipeline,
}

impl Pipelines {
    pub(crate) fn new(gpu: &Gpu, format: vk::Format) -> Result<Self, Error> {
        let bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let set_layout = unsafe {
            gpu.device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default()
                    .flags(vk::DescriptorSetLayoutCreateFlags::PUSH_DESCRIPTOR)
                    .bindings(&bindings),
                None,
            )?
        };
        let constants = [vk::PushConstantRange::default()
            .stage_flags(CONSTANT_STAGES)
            .size(JOIN_OFFSET + size_of::<PopupJoin>() as u32)];
        let set_layouts = [set_layout];
        let layout = unsafe {
            gpu.device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&set_layouts)
                    .push_constant_ranges(&constants),
                None,
            )?
        };
        let made = |spirv, stride, attributes| {
            move || pipeline(gpu, layout, format, spirv, stride, attributes)
        };
        let (quad, glyph, curve, image) = std::thread::scope(|scope| {
            let quad = scope.spawn(made(QUAD_SPIRV, size_of::<Quad>(), 4));
            let glyph = scope.spawn(made(GLYPH_SPIRV, size_of::<GlyphQuad>(), 4));
            let curve = scope.spawn(made(CURVE_SPIRV, size_of::<Curve>(), 4));
            let image = made(IMAGE_SPIRV, size_of::<ImageQuad>(), 5)();
            (quad.join(), glyph.join(), curve.join(), image)
        });
        let quad = quad.expect("making a pipeline doesn't panic")?;
        let glyph = glyph.expect("making a pipeline doesn't panic")?;
        let curve = curve.expect("making a pipeline doesn't panic")?;
        let image = image?;
        Ok(Self {
            set_layout,
            layout,
            quad,
            glyph,
            image,
            curve,
        })
    }

    pub(crate) fn destroy(&self, gpu: &Gpu) {
        unsafe {
            gpu.device.destroy_pipeline(self.quad, None);
            gpu.device.destroy_pipeline(self.glyph, None);
            gpu.device.destroy_pipeline(self.image, None);
            gpu.device.destroy_pipeline(self.curve, None);
            gpu.device.destroy_pipeline_layout(self.layout, None);
            gpu.device
                .destroy_descriptor_set_layout(self.set_layout, None);
        }
    }
}

fn pipeline(
    gpu: &Gpu,
    layout: vk::PipelineLayout,
    format: vk::Format,
    spirv: &[u8],
    stride: usize,
    vec4_attributes: u32,
) -> Result<vk::Pipeline, Error> {
    let code = ash::util::read_spv(&mut Cursor::new(spirv))?;
    let module = unsafe {
        gpu.device
            .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None)?
    };
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(module)
            .name(c"vs_main"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(module)
            .name(c"fs_main"),
    ];
    let bindings = [vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(stride as u32)
        .input_rate(vk::VertexInputRate::INSTANCE)];
    let attributes: Vec<_> = (0..vec4_attributes)
        .map(|location| {
            vk::VertexInputAttributeDescription::default()
                .location(location)
                .binding(0)
                .format(vk::Format::R32G32B32A32_SFLOAT)
                .offset(location * 16)
        })
        .collect();
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attributes);
    let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_STRIP);
    let viewport = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let blend_attachments = [vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::ONE)
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .alpha_blend_op(vk::BlendOp::ADD)
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_attachments);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let formats = [format];
    let mut rendering =
        vk::PipelineRenderingCreateInfo::default().color_attachment_formats(&formats);
    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&assembly)
        .viewport_state(&viewport)
        .rasterization_state(&raster)
        .multisample_state(&multisample)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic)
        .layout(layout)
        .push(&mut rendering);
    let result = unsafe {
        gpu.device
            .create_graphics_pipelines(vk::PipelineCache::null(), &[info], None)
            .map_err(|(_, error)| error)
    };
    unsafe { gpu.device.destroy_shader_module(module, None) };
    Ok(result?[0])
}
