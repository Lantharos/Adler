use ash::vk;

use crate::Error;
use crate::buffer::HostBuffer;
use crate::gpu::Gpu;

const INITIAL_INSTANCE_BYTES: u64 = 64 * 1024;
const INITIAL_STAGING_BYTES: u64 = 64 * 1024;

pub(crate) struct Frame {
    pool: vk::CommandPool,
    pub(crate) cmd: vk::CommandBuffer,
    pub(crate) fence: vk::Fence,
    pub(crate) acquired: vk::Semaphore,
    pub(crate) quads: HostBuffer,
    pub(crate) glyphs: HostBuffer,
    pub(crate) staging: HostBuffer,
}

impl Frame {
    pub(crate) fn new(gpu: &Gpu) -> Result<Self, Error> {
        let device = &gpu.device;
        let pool = unsafe {
            device.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .flags(vk::CommandPoolCreateFlags::TRANSIENT)
                    .queue_family_index(gpu.family),
                None,
            )?
        };
        let cmd = unsafe {
            device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )?[0]
        };
        let fence = unsafe {
            device.create_fence(
                &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                None,
            )?
        };
        let acquired =
            unsafe { device.create_semaphore(&vk::SemaphoreCreateInfo::default(), None)? };
        Ok(Self {
            pool,
            cmd,
            fence,
            acquired,
            quads: HostBuffer::new(
                gpu,
                INITIAL_INSTANCE_BYTES,
                vk::BufferUsageFlags::VERTEX_BUFFER,
            )?,
            glyphs: HostBuffer::new(
                gpu,
                INITIAL_INSTANCE_BYTES,
                vk::BufferUsageFlags::VERTEX_BUFFER,
            )?,
            staging: HostBuffer::new(
                gpu,
                INITIAL_STAGING_BYTES,
                vk::BufferUsageFlags::TRANSFER_SRC,
            )?,
        })
    }

    pub(crate) fn begin(&self, gpu: &Gpu) -> Result<(), Error> {
        unsafe {
            gpu.device
                .reset_command_pool(self.pool, vk::CommandPoolResetFlags::empty())?;
            gpu.device.begin_command_buffer(
                self.cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
        }
        Ok(())
    }

    pub(crate) fn destroy(&mut self, gpu: &Gpu) {
        self.quads.destroy(gpu);
        self.glyphs.destroy(gpu);
        self.staging.destroy(gpu);
        unsafe {
            gpu.device.destroy_semaphore(self.acquired, None);
            gpu.device.destroy_fence(self.fence, None);
            gpu.device.destroy_command_pool(self.pool, None);
        }
    }
}
