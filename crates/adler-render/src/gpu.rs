use std::ffi::{CStr, c_void};

use ash::vk;
use ash::vk::TaggedStructure;

use crate::Error;

pub(crate) struct Gpu {
    _entry: ash::Entry,
    pub(crate) instance: ash::Instance,
    pub(crate) surface_fns: ash::khr::surface::Instance,
    pub(crate) physical: vk::PhysicalDevice,
    pub(crate) memory: vk::PhysicalDeviceMemoryProperties,
    pub(crate) device: ash::Device,
    pub(crate) swapchain_fns: ash::khr::swapchain::Device,
    pub(crate) queue: vk::Queue,
    pub(crate) family: u32,
}

impl Gpu {
    pub(crate) fn new(
        display: *mut c_void,
        surface: *mut c_void,
    ) -> Result<(Self, vk::SurfaceKHR), Error> {
        let entry = unsafe { ash::Entry::load()? };
        let app = vk::ApplicationInfo::default()
            .application_name(c"Adler")
            .engine_name(c"Adler")
            .api_version(vk::API_VERSION_1_3);
        let extensions = [
            ash::khr::surface::NAME.as_ptr(),
            ash::khr::wayland_surface::NAME.as_ptr(),
        ];
        let instance = unsafe {
            entry.create_instance(
                &vk::InstanceCreateInfo::default()
                    .application_info(&app)
                    .enabled_extension_names(&extensions),
                None,
            )?
        };
        let surface_fns = ash::khr::surface::Instance::load(&entry, &instance);
        let wayland_fns = ash::khr::wayland_surface::Instance::load(&entry, &instance);
        let vk_surface = unsafe {
            wayland_fns.create_wayland_surface(
                &vk::WaylandSurfaceCreateInfoKHR::default()
                    .display(display.cast())
                    .surface(surface.cast()),
                None,
            )?
        };

        let (physical, family) =
            pick_device(&instance, &surface_fns, &wayland_fns, vk_surface, display)?;
        let memory = unsafe { instance.get_physical_device_memory_properties(physical) };

        let priorities = [1.0];
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&priorities)];
        let device_extensions = [ash::khr::swapchain::NAME.as_ptr()];
        let mut features13 = vk::PhysicalDeviceVulkan13Features::default()
            .dynamic_rendering(true)
            .synchronization2(true);
        let device = unsafe {
            instance.create_device(
                physical,
                &vk::DeviceCreateInfo::default()
                    .queue_create_infos(&queues)
                    .enabled_extension_names(&device_extensions)
                    .push(&mut features13),
                None,
            )?
        };
        let queue = unsafe { device.get_device_queue(family, 0) };
        let swapchain_fns = ash::khr::swapchain::Device::load(&instance, &device);

        Ok((
            Self {
                _entry: entry,
                instance,
                surface_fns,
                physical,
                memory,
                device,
                swapchain_fns,
                queue,
                family,
            },
            vk_surface,
        ))
    }

    pub(crate) fn memory_type(
        &self,
        requirements: vk::MemoryRequirements,
        flags: vk::MemoryPropertyFlags,
    ) -> Result<u32, Error> {
        (0..self.memory.memory_type_count)
            .find(|&index| {
                requirements.memory_type_bits & (1 << index) != 0
                    && self.memory.memory_types[index as usize]
                        .property_flags
                        .contains(flags)
            })
            .ok_or_else(|| "no memory type fits this resource".into())
    }
}

fn pick_device(
    instance: &ash::Instance,
    surface_fns: &ash::khr::surface::Instance,
    wayland_fns: &ash::khr::wayland_surface::Instance,
    surface: vk::SurfaceKHR,
    display: *mut c_void,
) -> Result<(vk::PhysicalDevice, u32), Error> {
    let mut candidates = Vec::new();
    for physical in unsafe { instance.enumerate_physical_devices()? } {
        let properties = unsafe { instance.get_physical_device_properties(physical) };
        if properties.api_version < vk::API_VERSION_1_3 {
            continue;
        }
        let families = unsafe { instance.get_physical_device_queue_family_properties(physical) };
        let family = families.iter().enumerate().position(|(index, family)| {
            let index = index as u32;
            family.queue_flags.contains(vk::QueueFlags::GRAPHICS)
                && unsafe {
                    wayland_fns.get_physical_device_wayland_presentation_support(
                        physical,
                        index,
                        display.cast(),
                    ) && surface_fns
                        .get_physical_device_surface_support(physical, index, surface)
                        .unwrap_or(false)
                }
        });
        if let Some(family) = family {
            candidates.push((
                device_rank(properties.device_type),
                physical,
                family as u32,
                properties,
            ));
        }
    }
    candidates.sort_by_key(|candidate| candidate.0);
    let (_, physical, family, properties) = candidates
        .into_iter()
        .next()
        .ok_or("no Vulkan 1.3 device can present to this display")?;
    let name = unsafe { CStr::from_ptr(properties.device_name.as_ptr()) };
    eprintln!("adler: rendering on {}", name.to_string_lossy());
    Ok((physical, family))
}

fn device_rank(kind: vk::PhysicalDeviceType) -> u8 {
    match kind {
        vk::PhysicalDeviceType::DISCRETE_GPU => 0,
        vk::PhysicalDeviceType::INTEGRATED_GPU => 1,
        vk::PhysicalDeviceType::VIRTUAL_GPU => 2,
        _ => 3,
    }
}
