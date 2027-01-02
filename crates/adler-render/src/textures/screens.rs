//! Buffers other programs draw into. Ones on the graphics card are read where they are, and of
//! ones in shared memory only what changed is copied.

use std::cell::Cell;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, IntoRawFd, OwnedFd};

use adler_scene::{DisplayList, Region, ScreenBuffer, ScreenMemory, ScreenPicture, ScreenPlane};
use ash::vk;
use ash::vk::TaggedStructure;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{SeekFrom, seek};
use rustix::ioctl::{Opcode, Updater, ioctl, opcode};

use super::upload::{copy_into, mip_range};
use super::{Look, Source, Texture, Textures};
use crate::Error;
use crate::buffer::HostBuffer;
use crate::frame::Frame;
use crate::gpu::Gpu;

const PIXEL_BYTES: usize = 4;
const DMA_BUF_SYNC_READ: u32 = 1;

#[repr(C)]
struct ExportSyncFile {
    flags: u32,
    fd: i32,
}

const EXPORT_SYNC_FILE: Opcode = opcode::read_write::<ExportSyncFile>(b'b', 2);

/// The drawing into a buffer that hasn't finished, if there is any.
fn unfinished(buffer: impl AsFd) -> Option<OwnedFd> {
    let mut export = ExportSyncFile {
        flags: DMA_BUF_SYNC_READ,
        fd: -1,
    };
    unsafe { ioctl(buffer, Updater::<EXPORT_SYNC_FILE, _>::new(&mut export)) }.ok()?;
    let fence = unsafe { OwnedFd::from_raw_fd(export.fd) };
    let now = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    let done = poll(&mut [PollFd::new(&fence, PollFlags::IN)], Some(&now)) == Ok(1);
    (!done).then_some(fence)
}

impl Look {
    /// A screen is always opaque, whatever its program leaves in the alpha byte.
    fn of(fourcc: u32) -> Option<Self> {
        use vk::ComponentSwizzle as Channel;
        let (format, [r, g, b]) = match &fourcc.to_le_bytes() {
            b"XR24" | b"AR24" => (
                vk::Format::B8G8R8A8_UNORM,
                [Channel::R, Channel::G, Channel::B],
            ),
            b"XB24" | b"AB24" => (
                vk::Format::R8G8B8A8_UNORM,
                [Channel::R, Channel::G, Channel::B],
            ),
            b"BX24" | b"BA24" => (
                vk::Format::R8G8B8A8_UNORM,
                [Channel::G, Channel::B, Channel::A],
            ),
            b"RX24" | b"RA24" => (
                vk::Format::R8G8B8A8_UNORM,
                [Channel::A, Channel::B, Channel::G],
            ),
            _ => return None,
        };
        Some(Self {
            format,
            channels: vk::ComponentMapping {
                r,
                g,
                b,
                a: Channel::ONE,
            },
        })
    }
}

/// Memory shared with the program that draws the screen.
pub(super) struct Mapping {
    start: *mut std::ffi::c_void,
    length: usize,
    copied: Cell<bool>,
}

unsafe impl Send for Mapping {}

impl Mapping {
    fn of(plane: &ScreenPlane, picture: &ScreenPicture) -> Result<Self, Error> {
        let row = picture.width as usize * PIXEL_BYTES;
        let length = plane.offset as usize + plane.stride as usize * picture.height as usize;
        if (plane.stride as usize) < row || seek(&plane.fd, SeekFrom::End(0))? < length as u64 {
            return Err("the screen's memory is too small for its picture".into());
        }
        let start = unsafe {
            rustix::mm::mmap(
                std::ptr::null_mut(),
                length,
                rustix::mm::ProtFlags::READ,
                rustix::mm::MapFlags::SHARED,
                &plane.fd,
                0,
            )?
        };
        Ok(Self {
            start,
            length,
            copied: Cell::new(false),
        })
    }

    /// The program may be drawing while this reads, so it goes by pointers and never by reference.
    fn row(&self, at: usize, length: usize) -> *const u8 {
        assert!(at + length <= self.length);
        unsafe { self.start.cast::<u8>().add(at) }
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe {
            rustix::mm::munmap(self.start, self.length).expect("it was mapped with this size")
        };
    }
}

impl Textures {
    /// Brings the screens in a list up to date, and waits for whoever draws them.
    pub(crate) fn show_screens(
        &mut self,
        gpu: &Gpu,
        frame: &mut Frame,
        list: &DisplayList,
    ) -> Result<(), Error> {
        for screen in &list.screens {
            if self.textures.contains_key(&screen.id()) {
                continue;
            }
            match self.adopt(gpu, screen) {
                Ok(texture) => {
                    self.textures.insert(screen.id(), texture);
                }
                Err(error) => {
                    eprintln!("adler: can't show a screen: {error}");
                    screen.refuse();
                }
            }
        }
        let mut copies = Vec::new();
        let mut shares = false;
        for screen in &list.screens {
            let Some(texture) = self.textures.get(&screen.id()) else {
                continue;
            };
            match (&screen.picture().memory, &texture.source) {
                (ScreenMemory::Dmabuf { planes, .. }, _) => {
                    if let Some(drawing) = unfinished(&planes[0].fd) {
                        frame.wait_for(gpu, drawing)?;
                    }
                    hand_over(gpu, frame.cmd, texture.image, Hand::In);
                }
                (ScreenMemory::Shared(plane), Source::Screen(_, Some(mapping))) => {
                    shares = true;
                    let unread = screen.take_unread();
                    let fresh = !mapping.copied.replace(true);
                    let region = if fresh {
                        screen.picture().whole()
                    } else {
                        unread
                    };
                    if !region.is_empty() {
                        copies.push((texture.image, mapping, plane, region, fresh));
                    }
                }
                _ => unreachable!("shared memory is mapped when it's adopted"),
            }
        }
        if !shares {
            frame.drop_screens(gpu);
        }
        let bytes = copies.iter().map(|copy| size_of(copy.3)).sum();
        if bytes == 0 {
            return Ok(());
        }
        let staging = match &mut frame.screens {
            Some(staging) => staging,
            none => none.insert(HostBuffer::new(
                gpu,
                bytes,
                vk::BufferUsageFlags::TRANSFER_SRC,
            )?),
        };
        staging.reserve(gpu, bytes)?;
        let mut offset = 0;
        for (image, mapping, plane, region, fresh) in copies {
            let row = region.width() as usize * PIXEL_BYTES;
            let first = plane.offset as usize + region.x0 as usize * PIXEL_BYTES;
            for (line, y) in (region.y0..region.y1).enumerate() {
                let from = mapping.row(first + y as usize * plane.stride as usize, row);
                unsafe { staging.write_from(offset as usize + line * row, from, row) };
            }
            let layout = if fresh {
                vk::ImageLayout::UNDEFINED
            } else {
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
            };
            let from = (staging.buffer, offset);
            copy_into(gpu, frame.cmd, from, image, region, layout);
            offset += size_of(region);
        }
        Ok(())
    }

    /// Lets the programs behind the screens in a list draw into them again.
    pub(crate) fn give_back_screens(&self, gpu: &Gpu, cmd: vk::CommandBuffer, list: &DisplayList) {
        for screen in &list.screens {
            if let ScreenMemory::Dmabuf { .. } = screen.picture().memory
                && let Some(texture) = self.textures.get(&screen.id())
            {
                hand_over(gpu, cmd, texture.image, Hand::Back);
            }
        }
    }

    fn adopt(&self, gpu: &Gpu, screen: &ScreenBuffer) -> Result<Texture, Error> {
        let picture = screen.picture();
        let look = Look::of(picture.fourcc).ok_or("its pixels are laid out in an unknown way")?;
        match &picture.memory {
            ScreenMemory::Dmabuf { modifier, planes } => {
                let mut texture = Texture {
                    image: layout_over(gpu, picture, look, *modifier, planes)?,
                    memory: vk::DeviceMemory::null(),
                    view: vk::ImageView::null(),
                    last_used: self.submit,
                    size: 0,
                    source: Source::Screen(screen.downgrade(), None),
                };
                if let Err(error) = texture.import(gpu, look, &planes[0]) {
                    texture.destroy(gpu);
                    return Err(error);
                }
                Ok(texture)
            }
            ScreenMemory::Shared(plane) => {
                let mapping = Mapping::of(plane, picture)?;
                let source = Source::Screen(screen.downgrade(), Some(mapping));
                self.allocate(gpu, (picture.width, picture.height), 1, look, source)
            }
        }
    }
}

fn size_of(region: Region) -> u64 {
    u64::from(region.width()) * u64::from(region.height()) * PIXEL_BYTES as u64
}

fn layout_over(
    gpu: &Gpu,
    picture: &ScreenPicture,
    look: Look,
    modifier: u64,
    planes: &[ScreenPlane],
) -> Result<vk::Image, Error> {
    let layouts: Vec<_> = planes
        .iter()
        .map(|plane| vk::SubresourceLayout {
            offset: u64::from(plane.offset),
            row_pitch: u64::from(plane.stride),
            ..Default::default()
        })
        .collect();
    let mut explicit = vk::ImageDrmFormatModifierExplicitCreateInfoEXT::default()
        .drm_format_modifier(modifier)
        .plane_layouts(&layouts);
    let mut external = vk::ExternalMemoryImageCreateInfo::default()
        .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
    Ok(unsafe {
        gpu.device.create_image(
            &vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(look.format)
                .extent(vk::Extent3D {
                    width: picture.width,
                    height: picture.height,
                    depth: 1,
                })
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
                .usage(vk::ImageUsageFlags::SAMPLED)
                .sharing_mode(vk::SharingMode::EXCLUSIVE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .push(&mut external)
                .push(&mut explicit),
            None,
        )?
    })
}

impl Texture {
    fn import(&mut self, gpu: &Gpu, look: Look, plane: &ScreenPlane) -> Result<(), Error> {
        let device = &gpu.device;
        let fd = plane.fd.try_clone()?;
        let mut allowed = vk::MemoryFdPropertiesKHR::default();
        let mut requirements = unsafe {
            gpu.memory_fd.get_memory_fd_properties(
                vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT,
                fd.as_raw_fd(),
                &mut allowed,
            )?;
            device.get_image_memory_requirements(self.image)
        };
        if requirements.size > seek(&fd, SeekFrom::End(0))? {
            return Err("the screen's buffer is too small for its picture".into());
        }
        requirements.memory_type_bits &= allowed.memory_type_bits;
        let memory_type = gpu.memory_type(requirements, vk::MemoryPropertyFlags::empty())?;
        let mut import = vk::ImportMemoryFdInfoKHR::default()
            .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT)
            .fd(fd.as_raw_fd());
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(self.image);
        self.memory = unsafe {
            device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(memory_type)
                    .push(&mut import)
                    .push(&mut dedicated),
                None,
            )?
        };
        let _ = fd.into_raw_fd();
        unsafe { device.bind_image_memory(self.image, self.memory, 0)? };
        self.view = unsafe {
            device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(self.image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(look.format)
                    .components(look.channels)
                    .subresource_range(mip_range(0, 1)),
                None,
            )?
        };
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hand {
    In,
    Back,
}

/// Moves a buffer between the program that draws it and this one.
fn hand_over(gpu: &Gpu, cmd: vk::CommandBuffer, image: vk::Image, hand: Hand) {
    let theirs = (
        vk::ImageLayout::GENERAL,
        vk::PipelineStageFlags2::NONE,
        vk::AccessFlags2::NONE,
        vk::QUEUE_FAMILY_FOREIGN_EXT,
    );
    let ours = (
        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        vk::PipelineStageFlags2::FRAGMENT_SHADER,
        vk::AccessFlags2::SHADER_SAMPLED_READ,
        gpu.family,
    );
    let (from, to) = match hand {
        Hand::In => (theirs, ours),
        Hand::Back => (ours, theirs),
    };
    let barrier = [vk::ImageMemoryBarrier2::default()
        .src_stage_mask(from.1)
        .src_access_mask(from.2)
        .dst_stage_mask(to.1)
        .dst_access_mask(to.2)
        .old_layout(from.0)
        .new_layout(to.0)
        .src_queue_family_index(from.3)
        .dst_queue_family_index(to.3)
        .image(image)
        .subresource_range(mip_range(0, 1))];
    unsafe {
        gpu.device.cmd_pipeline_barrier2(
            cmd,
            &vk::DependencyInfo::default().image_memory_barriers(&barrier),
        )
    };
}
