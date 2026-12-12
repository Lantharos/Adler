use std::os::fd::{FromRawFd, OwnedFd};

use adler_scene::{DisplayList, Region};
use adler_text::GlyphAtlas;
use ash::vk;

use crate::Error;
use crate::atlas::AtlasTexture;
use crate::draw::Draw;
use crate::frame::Frame;
use crate::gpu::Gpu;
use crate::pipelines::Pipelines;
use crate::present::{DamageHistory, Format, NewTarget, Target};
use crate::textures::Textures;

const FRAMES_IN_FLIGHT: usize = 2;
const MAX_TARGETS: usize = 4;

pub struct Presentation {
    pub target: u32,
    pub acquire: u64,
    pub release: u64,
    pub damage: Vec<Region>,
}

pub struct Renderer {
    gpu: Gpu,
    pipelines: Pipelines,
    atlas: AtlasTexture,
    textures: Textures,
    frames: Vec<Frame>,
    current: usize,
    format: Format,
    targets: Vec<Target>,
    next_target: u32,
    new_targets: Vec<NewTarget>,
    retired: Vec<u32>,
    history: DamageHistory,
    size: (u32, u32),
    resized: bool,
}

impl Renderer {
    pub fn new(
        main_device: u64,
        formats: &[(u32, u64)],
        size: (u32, u32),
        atlas_size: u32,
    ) -> Result<Self, Error> {
        let gpu = Gpu::new(main_device)?;
        let format = Format::choose(&gpu, formats)?;
        let pipelines = Pipelines::new(&gpu, format.vk)?;
        let atlas = AtlasTexture::new(&gpu, atlas_size)?;
        let frames = (0..FRAMES_IN_FLIGHT)
            .map(|_| Frame::new(&gpu))
            .collect::<Result<_, _>>()?;
        let textures = Textures::new(&gpu)?;
        Ok(Self {
            gpu,
            pipelines,
            atlas,
            textures,
            frames,
            current: 0,
            format,
            targets: Vec::new(),
            next_target: 0,
            new_targets: Vec::new(),
            retired: Vec::new(),
            history: DamageHistory::default(),
            size,
            resized: true,
        })
    }

    pub fn resize(&mut self, size: (u32, u32)) -> Result<(), Error> {
        if self.size == size {
            return Ok(());
        }
        unsafe { self.gpu.device.device_wait_idle()? };
        for mut target in self.targets.drain(..) {
            self.retired.push(target.id);
            target.destroy(&self.gpu);
        }
        self.size = size;
        self.resized = true;
        Ok(())
    }

    pub fn take_new_targets(&mut self) -> Vec<NewTarget> {
        std::mem::take(&mut self.new_targets)
    }

    pub fn take_retired(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.retired)
    }

    pub fn render(
        &mut self,
        list: &DisplayList,
        atlas: &mut GlyphAtlas,
        clear: [f32; 4],
    ) -> Result<Option<Presentation>, Error> {
        let full = Region::new(0, 0, self.size.0 as i32, self.size.1 as i32);
        let damage: Vec<Region> = if self.resized {
            vec![full]
        } else {
            list.damage
                .iter()
                .map(|region| region.intersect(full))
                .filter(|region| !region.is_empty())
                .collect()
        };
        if damage.is_empty() {
            return Ok(None);
        }
        let frame_number = self.history.record(
            damage
                .iter()
                .fold(Region::default(), |all, region| all.union(*region)),
        );

        let index = self.free_target()?;
        let region = self.history.since(self.targets[index].rendered, full);
        self.record_and_submit(index, list, atlas, region, clear)?;

        let target = &mut self.targets[index];
        let acquire = target.point + 1;
        let release = target.point + 2;
        target.point = release;
        target.rendered = Some(frame_number);
        self.current = (self.current + 1) % FRAMES_IN_FLIGHT;
        self.resized = false;
        Ok(Some(Presentation {
            target: target.id,
            acquire,
            release,
            damage,
        }))
    }

    fn free_target(&mut self) -> Result<usize, Error> {
        let mut newest_free = None;
        for (index, target) in self.targets.iter().enumerate() {
            if target.is_free(&self.gpu)?
                && newest_free
                    .is_none_or(|best: usize| target.rendered > self.targets[best].rendered)
            {
                newest_free = Some(index);
            }
        }
        if let Some(index) = newest_free {
            return Ok(index);
        }
        if self.targets.len() < MAX_TARGETS {
            let (target, shared) =
                Target::new(&self.gpu, self.next_target, self.size, &self.format)?;
            self.next_target += 1;
            self.targets.push(target);
            self.new_targets.push(shared);
            return Ok(self.targets.len() - 1);
        }
        let oldest = (0..self.targets.len())
            .min_by_key(|&index| self.targets[index].point)
            .expect("the pool is full");
        self.targets[oldest].wait_until_free(&self.gpu)?;
        Ok(oldest)
    }

    fn record_and_submit(
        &mut self,
        index: usize,
        list: &DisplayList,
        atlas: &mut GlyphAtlas,
        region: Region,
        clear: [f32; 4],
    ) -> Result<(), Error> {
        let device = &self.gpu.device;
        let frame = &mut self.frames[self.current];
        unsafe {
            device.wait_for_fences(&[frame.fence], true, u64::MAX)?;
            device.reset_fences(&[frame.fence])?;
        }
        self.textures.frame_reused(&self.gpu, self.current);
        frame
            .quads
            .write(&self.gpu, bytemuck::cast_slice(&list.quads))?;
        frame
            .glyphs
            .write(&self.gpu, bytemuck::cast_slice(&list.glyphs))?;
        frame
            .images
            .write(&self.gpu, bytemuck::cast_slice(&list.images))?;
        frame.begin(&self.gpu)?;
        self.textures
            .prepare(&self.gpu, frame.cmd, self.current, &list.textures)?;
        self.atlas
            .record_upload(&self.gpu, frame.cmd, &mut frame.staging, atlas)?;

        let frame = &self.frames[self.current];
        let target = &self.targets[index];
        Draw {
            gpu: &self.gpu,
            pipelines: &self.pipelines,
            atlas: &self.atlas,
            textures: &self.textures,
            frame,
            target,
            size: self.size,
        }
        .record(list, region, clear);

        let signals = [vk::SemaphoreSubmitInfo::default()
            .semaphore(frame.rendered)
            .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)];
        let commands = [vk::CommandBufferSubmitInfo::default().command_buffer(frame.cmd)];
        unsafe {
            device.end_command_buffer(frame.cmd)?;
            device.queue_submit2(
                self.gpu.queue,
                &[vk::SubmitInfo2::default()
                    .command_buffer_infos(&commands)
                    .signal_semaphore_infos(&signals)],
                frame.fence,
            )?;
        }
        let sync_file = unsafe {
            self.gpu.semaphore_fd.get_semaphore_fd(
                &vk::SemaphoreGetFdInfoKHR::default()
                    .semaphore(frame.rendered)
                    .handle_type(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD),
            )?
        };
        self.gpu
            .render_node
            .signal_after(target.timeline, target.point + 1, unsafe {
                OwnedFd::from_raw_fd(sync_file)
            })
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        let gpu = &self.gpu;
        unsafe {
            let _ = gpu.device.device_wait_idle();
            for frame in &mut self.frames {
                frame.destroy(gpu);
            }
            for target in &mut self.targets {
                target.destroy(gpu);
            }
            self.atlas.destroy(gpu);
            self.textures.destroy(gpu);
            self.pipelines.destroy(gpu);
            gpu.device.destroy_device(None);
            gpu.instance.destroy_instance(None);
        }
    }
}
