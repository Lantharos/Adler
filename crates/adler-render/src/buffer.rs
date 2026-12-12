use ash::vk;

use crate::Error;
use crate::gpu::Gpu;

pub(crate) struct HostBuffer {
    pub(crate) buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    mapped: *mut u8,
    capacity: u64,
    usage: vk::BufferUsageFlags,
}

impl HostBuffer {
    pub(crate) fn new(
        gpu: &Gpu,
        capacity: u64,
        usage: vk::BufferUsageFlags,
    ) -> Result<Self, Error> {
        let device = &gpu.device;
        let buffer = unsafe {
            device.create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(capacity)
                    .usage(usage)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE),
                None,
            )?
        };
        let requirements = unsafe { device.get_buffer_memory_requirements(buffer) };
        let memory_type = gpu.memory_type(
            requirements,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        )?;
        let memory = unsafe {
            device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(memory_type),
                None,
            )?
        };
        unsafe { device.bind_buffer_memory(buffer, memory, 0)? };
        let mapped =
            unsafe { device.map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())? };
        Ok(Self {
            buffer,
            memory,
            mapped: mapped.cast(),
            capacity,
            usage,
        })
    }

    pub(crate) fn reserve(&mut self, gpu: &Gpu, needed: u64) -> Result<(), Error> {
        if needed > self.capacity {
            let usage = self.usage;
            self.destroy(gpu);
            *self = Self::new(gpu, needed.next_power_of_two(), usage)?;
        }
        Ok(())
    }

    pub(crate) fn write(&mut self, gpu: &Gpu, bytes: &[u8]) -> Result<(), Error> {
        self.reserve(gpu, bytes.len() as u64)?;
        self.write_at(0, bytes);
        Ok(())
    }

    pub(crate) fn write_at(&mut self, offset: usize, bytes: &[u8]) {
        assert!((offset + bytes.len()) as u64 <= self.capacity);
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.mapped.add(offset), bytes.len())
        };
    }

    pub(crate) fn destroy(&mut self, gpu: &Gpu) {
        unsafe {
            gpu.device.destroy_buffer(self.buffer, None);
            gpu.device.free_memory(self.memory, None);
        }
    }
}
