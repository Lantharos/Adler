use std::collections::HashMap;
use std::os::fd::{AsFd, BorrowedFd, FromRawFd, OwnedFd};

use adler_scene::{DisplayList, Region};
use adler_text::GlyphAtlas;
use ash::vk;

use crate::Error;
use crate::atlas::AtlasTexture;
use crate::draw::Draw;
use crate::frame::Frames;
use crate::gpu::Gpu;
use crate::pipelines::Pipelines;
use crate::present::{Format, NewTarget, Releases, Surface, Target, WarmTargets};
use crate::textures::Textures;

pub struct Presentation {
    pub target: u32,
    pub acquire: u64,
    pub release: u64,
    pub damage: Vec<Region>,
    pub extent: (u32, u32),
}

pub struct Slot {
    surface: u32,
    index: usize,
}

pub struct Renderer {
    gpu: Gpu,
    pipelines: Pipelines,
    atlas: AtlasTexture,
    textures: Textures,
    frames: Frames,
    format: Format,
    surfaces: HashMap<u32, Surface>,
    next_target: u32,
    new_targets: Vec<NewTarget>,
    warm: WarmTargets,
    releases: Releases,
    retired: Vec<u32>,
    retiring: Vec<Target>,
}

impl Renderer {
    pub fn new(main_device: u64, formats: &[(u32, u64)], atlas_size: u32) -> Result<Self, Error> {
        let gpu = Gpu::new(main_device)?;
        let format = Format::choose(&gpu, formats)?;
        let pipelines = Pipelines::new(&gpu, format.vk)?;
        let atlas = AtlasTexture::new(&gpu, atlas_size)?;
        let textures = Textures::new(&gpu)?;
        Ok(Self {
            gpu,
            pipelines,
            atlas,
            textures,
            frames: Frames::default(),
            format,
            surfaces: HashMap::new(),
            next_target: 0,
            new_targets: Vec::new(),
            warm: WarmTargets::default(),
            releases: Releases::new()?,
            retired: Vec::new(),
            retiring: Vec::new(),
        })
    }

    fn reap_retiring(&mut self) {
        let gpu = &self.gpu;
        self.retiring.retain_mut(|target| {
            if target.is_free(gpu).unwrap_or(false) {
                target.destroy(gpu);
                false
            } else {
                true
            }
        });
    }

    fn retire(&mut self, targets: Vec<Target>) {
        for target in targets {
            self.retired.push(target.id);
            self.retiring.push(target);
        }
        self.reap_retiring();
    }

    pub fn add_surface(&mut self, surface: u32, size: (u32, u32)) {
        self.surfaces.insert(surface, Surface::new(size));
    }

    pub fn remove_surface(&mut self, surface: u32, reusable: bool) -> Result<(), Error> {
        if let Some(removed) = self.surfaces.remove(&surface) {
            self.warm
                .release(removed, reusable, &mut self.retired, &mut self.retiring);
            self.reap_retiring();
        }
        Ok(())
    }

    pub fn resize(&mut self, surface: u32, size: (u32, u32)) -> Result<(), Error> {
        let retired = pool(&mut self.surfaces, surface).resize(size);
        self.retire(retired);
        Ok(())
    }

    /// Makes the next frame of a surface that lost its buffer a whole one.
    pub fn renew(&mut self, surface: u32) {
        pool(&mut self.surfaces, surface).resized = true;
    }

    pub fn reserve(&mut self, surface: u32, size: (u32, u32)) -> Result<(), Error> {
        let retired = pool(&mut self.surfaces, surface).reserve(size);
        self.retire(retired);
        Ok(())
    }

    pub fn take_new_targets(&mut self) -> Vec<NewTarget> {
        std::mem::take(&mut self.new_targets)
    }

    pub fn take_retired(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.retired)
    }

    pub fn releases(&self) -> BorrowedFd<'_> {
        self.releases.as_fd()
    }

    pub fn clear_releases(&self) -> Result<(), Error> {
        self.releases.clear()
    }

    pub fn next_slot(&mut self, surface: u32) -> Result<Option<Slot>, Error> {
        let target_pool = pool(&mut self.surfaces, surface);
        self.warm.restore(&self.gpu, target_pool)?;
        let index = target_pool.next_target(&self.gpu)?;
        if index.is_none() {
            self.releases.watch(&self.gpu, &mut target_pool.targets)?;
        }
        Ok(index.map(|index| Slot { surface, index }))
    }

    pub fn render(
        &mut self,
        Slot { surface, index }: Slot,
        list: &DisplayList,
        atlas: &mut GlyphAtlas,
        clear: [f32; 4],
    ) -> Result<Option<Presentation>, Error> {
        let target_pool = pool(&mut self.surfaces, surface);
        let full = target_pool.full();
        let damage: Vec<Region> = if target_pool.resized {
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
        let frame_number = target_pool.history.record(&damage);
        if index == target_pool.targets.len() {
            let (target, shared) = Target::new(
                &self.gpu,
                self.next_target,
                target_pool.capacity,
                &self.format,
            )?;
            self.next_target += 1;
            target_pool.targets.push(target);
            self.new_targets.push(shared);
        }
        let regions = target_pool
            .history
            .since(target_pool.targets[index].rendered, full);
        self.record_and_submit(surface, index, list, atlas, &regions, clear)?;

        let target_pool = pool(&mut self.surfaces, surface);
        target_pool.resized = false;
        let extent = target_pool.size;
        let target = &mut target_pool.targets[index];
        let acquire = target.point + 1;
        let release = target.point + 2;
        target.point = release;
        target.rendered = Some(frame_number);
        Ok(Some(Presentation {
            target: target.id,
            acquire,
            release,
            damage,
            extent,
        }))
    }

    fn record_and_submit(
        &mut self,
        surface: u32,
        index: usize,
        list: &DisplayList,
        atlas: &mut GlyphAtlas,
        regions: &[Region],
        clear: [f32; 4],
    ) -> Result<(), Error> {
        self.reap_retiring();
        let (frame, submits) = self.frames.next(&self.gpu)?;
        frame
            .quads
            .write(&self.gpu, bytemuck::cast_slice(&list.quads))?;
        frame
            .glyphs
            .write(&self.gpu, bytemuck::cast_slice(&list.glyphs))?;
        frame
            .images
            .write(&self.gpu, bytemuck::cast_slice(&list.images))?;
        frame
            .curves
            .write(&self.gpu, bytemuck::cast_slice(&list.curves))?;
        frame.begin(&self.gpu)?;
        self.textures
            .prepare(&self.gpu, frame.cmd, &mut frame.upload, list, submits)?;
        self.textures
            .paint(&self.gpu, frame.cmd, &mut frame.canvas, list)?;
        self.textures.show_screens(&self.gpu, frame, list)?;
        self.atlas
            .record_upload(&self.gpu, frame.cmd, &mut frame.staging, atlas)?;

        let pool = &self.surfaces[&surface];
        let target = &pool.targets[index];
        Draw {
            gpu: &self.gpu,
            pipelines: &self.pipelines,
            atlas: &self.atlas,
            textures: &self.textures,
            frame,
            target,
            size: pool.size,
        }
        .record(list, regions, clear);
        self.textures.give_back_screens(&self.gpu, frame.cmd, list);

        let signals = [vk::SemaphoreSubmitInfo::default()
            .semaphore(frame.rendered)
            .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)];
        let waits: Vec<_> = frame.awaited[..frame.awaiting]
            .iter()
            .map(|&semaphore| {
                vk::SemaphoreSubmitInfo::default()
                    .semaphore(semaphore)
                    .stage_mask(vk::PipelineStageFlags2::FRAGMENT_SHADER)
            })
            .collect();
        let commands = [vk::CommandBufferSubmitInfo::default().command_buffer(frame.cmd)];
        unsafe {
            self.gpu.device.end_command_buffer(frame.cmd)?;
            self.gpu.device.queue_submit2(
                self.gpu.queue,
                &[vk::SubmitInfo2::default()
                    .wait_semaphore_infos(&waits)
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

fn pool(surfaces: &mut HashMap<u32, Surface>, surface: u32) -> &mut Surface {
    surfaces.get_mut(&surface).expect("the surface was added")
}

impl Drop for Renderer {
    fn drop(&mut self) {
        let gpu = &self.gpu;
        unsafe {
            let _ = gpu.device.device_wait_idle();
            self.frames.destroy(gpu);
            for surface in self.surfaces.values_mut() {
                surface.destroy(gpu);
            }
            for target in &mut self.retiring {
                target.destroy(gpu);
            }
            self.warm.destroy(gpu);
            self.atlas.destroy(gpu);
            self.textures.destroy(gpu);
            self.pipelines.destroy(gpu);
            gpu.device.destroy_device(None);
            gpu.instance.destroy_instance(None);
        }
    }
}
