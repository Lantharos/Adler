use ash::vk;

use crate::Error;
use crate::gpu::Gpu;

pub(crate) struct Swapchain {
    pub(crate) handle: vk::SwapchainKHR,
    pub(crate) format: vk::Format,
    pub(crate) extent: vk::Extent2D,
    pub(crate) images: Vec<vk::Image>,
    pub(crate) views: Vec<vk::ImageView>,
    pub(crate) presented: Vec<vk::Semaphore>,
}

impl Swapchain {
    pub(crate) fn new(
        gpu: &Gpu,
        surface: vk::SurfaceKHR,
        size: (u32, u32),
        old: vk::SwapchainKHR,
    ) -> Result<Self, Error> {
        let capabilities = unsafe {
            gpu.surface_fns
                .get_physical_device_surface_capabilities(gpu.physical, surface)?
        };
        let formats = unsafe {
            gpu.surface_fns
                .get_physical_device_surface_formats(gpu.physical, surface)?
        };
        let format = formats
            .iter()
            .find(|format| {
                matches!(
                    format.format,
                    vk::Format::B8G8R8A8_UNORM | vk::Format::R8G8B8A8_UNORM
                ) && format.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
            })
            .copied()
            .ok_or("the surface offers no 8-bit RGBA format")?;
        let extent = if capabilities.current_extent.width == u32::MAX {
            vk::Extent2D {
                width: size.0.clamp(
                    capabilities.min_image_extent.width,
                    capabilities.max_image_extent.width,
                ),
                height: size.1.clamp(
                    capabilities.min_image_extent.height,
                    capabilities.max_image_extent.height,
                ),
            }
        } else {
            capabilities.current_extent
        };
        let mut image_count = capabilities.min_image_count + 1;
        if capabilities.max_image_count > 0 {
            image_count = image_count.min(capabilities.max_image_count);
        }
        let alpha = if capabilities
            .supported_composite_alpha
            .contains(vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED)
        {
            vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED
        } else {
            vk::CompositeAlphaFlagsKHR::OPAQUE
        };
        let handle = unsafe {
            gpu.swapchain_fns.create_swapchain(
                &vk::SwapchainCreateInfoKHR::default()
                    .surface(surface)
                    .min_image_count(image_count)
                    .image_format(format.format)
                    .image_color_space(format.color_space)
                    .image_extent(extent)
                    .image_array_layers(1)
                    .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
                    .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                    .pre_transform(vk::SurfaceTransformFlagsKHR::IDENTITY)
                    .composite_alpha(alpha)
                    .present_mode(vk::PresentModeKHR::FIFO)
                    .clipped(true)
                    .old_swapchain(old),
                None,
            )?
        };
        let images = unsafe { gpu.swapchain_fns.get_swapchain_images(handle)? };
        let mut views = Vec::with_capacity(images.len());
        let mut presented = Vec::with_capacity(images.len());
        for &image in &images {
            views.push(unsafe {
                gpu.device.create_image_view(
                    &vk::ImageViewCreateInfo::default()
                        .image(image)
                        .view_type(vk::ImageViewType::TYPE_2D)
                        .format(format.format)
                        .subresource_range(color_range()),
                    None,
                )?
            });
            presented.push(unsafe {
                gpu.device
                    .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)?
            });
        }
        Ok(Self {
            handle,
            format: format.format,
            extent,
            images,
            views,
            presented,
        })
    }

    pub(crate) fn destroy(&mut self, gpu: &Gpu) {
        unsafe {
            for (&view, &semaphore) in self.views.iter().zip(&self.presented) {
                gpu.device.destroy_image_view(view, None);
                gpu.device.destroy_semaphore(semaphore, None);
            }
            gpu.swapchain_fns.destroy_swapchain(self.handle, None);
        }
    }
}

pub(crate) fn color_range() -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .level_count(1)
        .layer_count(1)
}
