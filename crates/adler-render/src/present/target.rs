use std::os::fd::{FromRawFd, OwnedFd};

use drm::control::syncobj;

use ash::vk;
use ash::vk::TaggedStructure;

use crate::Error;
use crate::gpu::{Gpu, color_range};
use crate::present::Format;

const PLANE_ASPECTS: [vk::ImageAspectFlags; 4] = [
    vk::ImageAspectFlags::MEMORY_PLANE_0_EXT,
    vk::ImageAspectFlags::MEMORY_PLANE_1_EXT,
    vk::ImageAspectFlags::MEMORY_PLANE_2_EXT,
    vk::ImageAspectFlags::MEMORY_PLANE_3_EXT,
];

pub struct TargetPlane {
    pub offset: u32,
    pub stride: u32,
}

pub struct NewTarget {
    pub id: u32,
    pub size: (u32, u32),
    pub fourcc: u32,
    pub modifier: u64,
    pub planes: Vec<TargetPlane>,
    pub memory: OwnedFd,
    pub timeline: OwnedFd,
}

pub(crate) struct Target {
    pub(crate) id: u32,
    pub(crate) image: vk::Image,
    pub(crate) view: vk::ImageView,
    memory: vk::DeviceMemory,
    pub(crate) bytes: u64,
    pub(crate) timeline: syncobj::Handle,
    pub(crate) point: u64,
    pub(crate) rendered: Option<u64>,
}

impl Target {
    pub(crate) fn new(
        gpu: &Gpu,
        id: u32,
        size: (u32, u32),
        format: &Format,
    ) -> Result<(Self, NewTarget), Error> {
        let device = &gpu.device;
        let modifiers: Vec<u64> = format
            .modifiers
            .iter()
            .map(|modifier| modifier.value)
            .collect();
        let mut external = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let mut modifier_list =
            vk::ImageDrmFormatModifierListCreateInfoEXT::default().drm_format_modifiers(&modifiers);
        let image = unsafe {
            device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(format.vk)
                    .extent(vk::Extent3D {
                        width: size.0,
                        height: size.1,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
                    .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE)
                    .initial_layout(vk::ImageLayout::UNDEFINED)
                    .push(&mut external)
                    .push(&mut modifier_list),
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
        let mut export = vk::ExportMemoryAllocateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let memory = match unsafe {
            device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(memory_type)
                    .push(&mut export)
                    .push(&mut dedicated),
                None,
            )
        } {
            Ok(memory) => memory,
            Err(error) => {
                unsafe { device.destroy_image(image, None) };
                return Err(error.into());
            }
        };
        let cleanup = |view: Option<vk::ImageView>| unsafe {
            if let Some(view) = view {
                device.destroy_image_view(view, None);
            }
            device.destroy_image(image, None);
            device.free_memory(memory, None);
        };
        if let Err(error) = unsafe { device.bind_image_memory(image, memory, 0) } {
            cleanup(None);
            return Err(error.into());
        }

        let mut chosen = vk::ImageDrmFormatModifierPropertiesEXT::default();
        if let Err(error) = unsafe {
            gpu.modifiers
                .get_image_drm_format_modifier_properties(image, &mut chosen)
        } {
            cleanup(None);
            return Err(error.into());
        }
        let modifier = chosen.drm_format_modifier;
        let planes = PLANE_ASPECTS[..format.planes(modifier) as usize]
            .iter()
            .map(|&aspect_mask| {
                let layout = unsafe {
                    device.get_image_subresource_layout(
                        image,
                        vk::ImageSubresource {
                            aspect_mask,
                            mip_level: 0,
                            array_layer: 0,
                        },
                    )
                };
                TargetPlane {
                    offset: layout.offset as u32,
                    stride: layout.row_pitch as u32,
                }
            })
            .collect();
        let memory_fd = match unsafe {
            gpu.memory_fd.get_memory_fd(
                &vk::MemoryGetFdInfoKHR::default()
                    .memory(memory)
                    .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT),
            )
        } {
            Ok(fd) => unsafe { OwnedFd::from_raw_fd(fd) },
            Err(error) => {
                cleanup(None);
                return Err(error.into());
            }
        };

        let view = match unsafe {
            device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(format.vk)
                    .subresource_range(color_range()),
                None,
            )
        } {
            Ok(view) => view,
            Err(error) => {
                cleanup(None);
                return Err(error.into());
            }
        };

        let (timeline, timeline_fd) = match gpu.render_node.create_timeline() {
            Ok(created) => created,
            Err(error) => {
                cleanup(Some(view));
                return Err(error);
            }
        };

        let target = Self {
            id,
            image,
            view,
            memory,
            bytes: requirements.size,
            timeline,
            point: 0,
            rendered: None,
        };
        let shared = NewTarget {
            id,
            size,
            fourcc: format.fourcc,
            modifier,
            planes,
            memory: memory_fd,
            timeline: timeline_fd,
        };
        Ok((target, shared))
    }

    pub(crate) fn is_free(&self, gpu: &Gpu) -> Result<bool, Error> {
        gpu.render_node.reached(self.timeline, self.point)
    }

    pub(crate) fn wait_until_free(&self, gpu: &Gpu) -> Result<(), Error> {
        gpu.render_node.wait(self.timeline, self.point)
    }

    pub(crate) fn destroy(&mut self, gpu: &Gpu) {
        gpu.render_node.destroy_timeline(self.timeline);
        unsafe {
            gpu.device.destroy_image_view(self.view, None);
            gpu.device.destroy_image(self.image, None);
            gpu.device.free_memory(self.memory, None);
        }
    }
}
