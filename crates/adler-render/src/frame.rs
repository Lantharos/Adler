use ash::vk;
use ash::vk::TaggedStructure;

use crate::Error;
use crate::buffer::{HostBuffer, Staging};
use crate::gpu::Gpu;

const INITIAL_INSTANCE_BYTES: u64 = 64 * 1024;
const MOST_FRAMES: usize = 8;

pub(crate) struct Frame {
    submit: u64,
    pool: vk::CommandPool,
    pub(crate) cmd: vk::CommandBuffer,
    pub(crate) fence: vk::Fence,
    pub(crate) rendered: vk::Semaphore,
    pub(crate) quads: HostBuffer,
    pub(crate) glyphs: HostBuffer,
    pub(crate) images: HostBuffer,
    pub(crate) curves: HostBuffer,
    pub(crate) staging: Staging,
    pub(crate) canvas: Staging,
    pub(crate) upload: Staging,
}

impl Frame {
    fn new(gpu: &Gpu) -> Result<Self, Error> {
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
        let mut export = vk::ExportSemaphoreCreateInfo::default()
            .handle_types(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD);
        let rendered = unsafe {
            device.create_semaphore(&vk::SemaphoreCreateInfo::default().push(&mut export), None)?
        };
        Ok(Self {
            submit: 0,
            pool,
            cmd,
            fence,
            rendered,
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
            images: HostBuffer::new(
                gpu,
                INITIAL_INSTANCE_BYTES,
                vk::BufferUsageFlags::VERTEX_BUFFER,
            )?,
            curves: HostBuffer::new(
                gpu,
                INITIAL_INSTANCE_BYTES,
                vk::BufferUsageFlags::VERTEX_BUFFER,
            )?,
            staging: Staging::new(gpu)?,
            canvas: Staging::new(gpu)?,
            upload: Staging::new(gpu)?,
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

    fn destroy(&mut self, gpu: &Gpu) {
        self.quads.destroy(gpu);
        self.glyphs.destroy(gpu);
        self.images.destroy(gpu);
        self.curves.destroy(gpu);
        self.staging.destroy(gpu);
        self.canvas.destroy(gpu);
        self.upload.destroy(gpu);
        unsafe {
            gpu.device.destroy_semaphore(self.rendered, None);
            gpu.device.destroy_fence(self.fence, None);
            gpu.device.destroy_command_pool(self.pool, None);
        }
    }
}

pub(crate) struct Submits {
    pub(crate) current: u64,
    pub(crate) finished: u64,
}

#[derive(Default)]
pub(crate) struct Frames {
    frames: Vec<Frame>,
    submits: u64,
}

impl Frames {
    pub(crate) fn next(&mut self, gpu: &Gpu) -> Result<(&mut Frame, Submits), Error> {
        let index = match self.free(gpu)? {
            Some(index) => index,
            None if self.frames.len() < MOST_FRAMES => {
                self.frames.push(Frame::new(gpu)?);
                self.frames.len() - 1
            }
            None => self.wait_for_oldest(gpu)?,
        };
        let mut finished = self.submits;
        for frame in &mut self.frames {
            if unsafe { gpu.device.get_fence_status(frame.fence)? } {
                frame.staging.drop_large(gpu);
                frame.canvas.drop_large(gpu);
                frame.upload.drop_large(gpu);
            } else {
                finished = finished.min(frame.submit - 1);
            }
        }
        self.submits += 1;
        let frame = &mut self.frames[index];
        frame.submit = self.submits;
        unsafe { gpu.device.reset_fences(&[frame.fence])? };
        Ok((
            frame,
            Submits {
                current: self.submits,
                finished,
            },
        ))
    }

    fn free(&self, gpu: &Gpu) -> Result<Option<usize>, Error> {
        for (index, frame) in self.frames.iter().enumerate() {
            if unsafe { gpu.device.get_fence_status(frame.fence)? } {
                return Ok(Some(index));
            }
        }
        Ok(None)
    }

    fn wait_for_oldest(&self, gpu: &Gpu) -> Result<usize, Error> {
        let (index, oldest) = self
            .frames
            .iter()
            .enumerate()
            .min_by_key(|(_, frame)| frame.submit)
            .expect("there are as many frames as allowed");
        unsafe {
            gpu.device
                .wait_for_fences(&[oldest.fence], true, u64::MAX)?;
        }
        Ok(index)
    }

    pub(crate) fn destroy(&mut self, gpu: &Gpu) {
        for frame in &mut self.frames {
            frame.destroy(gpu);
        }
    }
}
