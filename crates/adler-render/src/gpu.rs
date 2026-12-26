use std::ffi::CStr;
use std::path::{Path, PathBuf};

use ash::vk;
use ash::vk::TaggedStructure;

use crate::Error;
use crate::driver::{self, Driver};
use crate::render_node::RenderNode;

const DEVICE_EXTENSIONS: [&CStr; 5] = [
    ash::khr::external_memory_fd::NAME,
    ash::ext::external_memory_dma_buf::NAME,
    ash::ext::image_drm_format_modifier::NAME,
    ash::khr::external_semaphore_fd::NAME,
    ash::ext::queue_family_foreign::NAME,
];

pub(crate) struct Gpu {
    _entry: ash::Entry,
    pub(crate) instance: ash::Instance,
    pub(crate) physical: vk::PhysicalDevice,
    pub(crate) memory: vk::PhysicalDeviceMemoryProperties,
    pub(crate) device: ash::Device,
    pub(crate) memory_fd: ash::khr::external_memory_fd::Device,
    pub(crate) semaphore_fd: ash::khr::external_semaphore_fd::Device,
    pub(crate) modifiers: ash::ext::image_drm_format_modifier::Device,
    pub(crate) queue: vk::Queue,
    pub(crate) family: u32,
    pub(crate) render_node: RenderNode,
}

struct Picked {
    physical: vk::PhysicalDevice,
    family: u32,
    render_minor: i64,
}

impl Gpu {
    pub(crate) fn new(main_device: u64) -> Result<Self, Error> {
        Self::create(main_device, Driver::Card)
            .or_else(|error| Self::create(main_device, Driver::Processor).map_err(|_| error))
    }

    fn create(main_device: u64, driver: Driver) -> Result<Self, Error> {
        let entry = unsafe { ash::Entry::load()? };
        let app = vk::ApplicationInfo::default()
            .application_name(c"Adler")
            .engine_name(c"Adler")
            .api_version(vk::API_VERSION_1_4);
        let instance = driver::create_instance(&entry, &app, driver, main_device)?;
        let Picked {
            physical,
            family,
            render_minor,
        } = pick_device(&instance, driver, main_device)?;
        let render_node = RenderNode::open(render_minor)?;
        let memory = unsafe { instance.get_physical_device_memory_properties(physical) };

        let priorities = [1.0];
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&priorities)];
        let extensions = DEVICE_EXTENSIONS.map(CStr::as_ptr);
        let mut features13 = vk::PhysicalDeviceVulkan13Features::default()
            .dynamic_rendering(true)
            .synchronization2(true);
        let mut features14 = vk::PhysicalDeviceVulkan14Features::default().push_descriptor(true);
        let device = unsafe {
            instance.create_device(
                physical,
                &vk::DeviceCreateInfo::default()
                    .queue_create_infos(&queues)
                    .enabled_extension_names(&extensions)
                    .push(&mut features13)
                    .push(&mut features14),
                None,
            )?
        };
        let queue = unsafe { device.get_device_queue(family, 0) };

        Ok(Self {
            memory_fd: ash::khr::external_memory_fd::Device::load(&instance, &device),
            semaphore_fd: ash::khr::external_semaphore_fd::Device::load(&instance, &device),
            modifiers: ash::ext::image_drm_format_modifier::Device::load(&instance, &device),
            _entry: entry,
            instance,
            physical,
            memory,
            device,
            queue,
            family,
            render_node,
        })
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
    driver: Driver,
    main_device: u64,
) -> Result<Picked, Error> {
    let mut devices = unsafe { instance.enumerate_physical_devices()? };
    devices.sort_by_key(|&physical| {
        let properties = unsafe { instance.get_physical_device_properties(physical) };
        properties.device_type == vk::PhysicalDeviceType::CPU
    });
    for physical in devices {
        let properties = unsafe { instance.get_physical_device_properties(physical) };
        if properties.api_version < vk::API_VERSION_1_4 {
            continue;
        }
        let extensions = unsafe { instance.enumerate_device_extension_properties(physical)? };
        let supports = |name: &CStr| {
            extensions
                .iter()
                .any(|ext| ext.extension_name_as_c_str() == Ok(name))
        };
        if !DEVICE_EXTENSIONS.into_iter().all(supports) {
            continue;
        }
        let node = if driver == Driver::Processor {
            only_render_minor(&card_folder(main_device))
        } else if supports(ash::ext::physical_device_drm::NAME) {
            drm_render_minor(instance, physical, main_device)
        } else {
            venus_render_minor(instance, physical, main_device)
        };
        let Some(render_minor) = node else {
            continue;
        };
        let families = unsafe { instance.get_physical_device_queue_family_properties(physical) };
        if let Some(family) = families
            .iter()
            .position(|family| family.queue_flags.contains(vk::QueueFlags::GRAPHICS))
        {
            if let Ok(name) = properties.device_name_as_c_str() {
                eprintln!("adler: rendering on {}", name.to_string_lossy());
            }
            return Ok(Picked {
                physical,
                family: family as u32,
                render_minor,
            });
        }
    }
    Err("no Vulkan 1.4 device matches the compositor's GPU".into())
}

fn drm_render_minor(
    instance: &ash::Instance,
    physical: vk::PhysicalDevice,
    main_device: u64,
) -> Option<i64> {
    let wanted = (
        i64::from(rustix::fs::major(main_device)),
        i64::from(rustix::fs::minor(main_device)),
    );
    let mut drm = vk::PhysicalDeviceDrmPropertiesEXT::default();
    unsafe {
        instance.get_physical_device_properties2(
            physical,
            &mut vk::PhysicalDeviceProperties2::default().push(&mut drm),
        )
    };
    let primary = drm.has_primary == vk::TRUE && (drm.primary_major, drm.primary_minor) == wanted;
    let render = (drm.render_major, drm.render_minor) == wanted;
    (drm.has_render == vk::TRUE && (primary || render)).then_some(drm.render_minor)
}

fn venus_render_minor(
    instance: &ash::Instance,
    physical: vk::PhysicalDevice,
    main_device: u64,
) -> Option<i64> {
    let mut driver = vk::PhysicalDeviceDriverProperties::default();
    unsafe {
        instance.get_physical_device_properties2(
            physical,
            &mut vk::PhysicalDeviceProperties2::default().push(&mut driver),
        )
    };
    if driver.driver_id != vk::DriverId::MESA_VENUS {
        return None;
    }
    let device = card_folder(main_device).canonicalize().ok()?;
    let mut gpus = std::fs::read_dir("/sys/bus/virtio/drivers/virtio_gpu")
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().as_encoded_bytes().starts_with(b"virtio"));
    let gpu = gpus.next()?.path().canonicalize().ok()?;
    if gpus.next().is_some() || (gpu != device && gpu.parent() != Some(device.as_path())) {
        return None;
    }
    only_render_minor(&device)
}

fn card_folder(main_device: u64) -> PathBuf {
    let major = rustix::fs::major(main_device);
    let minor = rustix::fs::minor(main_device);
    PathBuf::from(format!("/sys/dev/char/{major}:{minor}/device"))
}

fn only_render_minor(device: &Path) -> Option<i64> {
    let mut nodes = std::fs::read_dir(device.join("drm"))
        .ok()?
        .filter_map(|entry| {
            entry
                .ok()?
                .file_name()
                .to_str()?
                .strip_prefix("renderD")?
                .parse()
                .ok()
        });
    let render = nodes.next()?;
    nodes.next().is_none().then_some(render)
}

pub(crate) fn color_range() -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: 0,
        level_count: 1,
        base_array_layer: 0,
        layer_count: 1,
    }
}
