use std::io::Write;
use std::os::fd::AsFd;

use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::QueueHandle;
use wayland_client::protocol::{wl_buffer, wl_shm, wl_surface};
use wayland_protocols::wp::viewporter::client::wp_viewport;

use crate::state::State;
use crate::surface::pane::Globals;

/// The pixels of a small picture that follows the pointer.
pub struct PointerPicture<'a> {
    pub width: u32,
    pub height: u32,
    pub premultiplied_rgba: &'a [u8],
}

/// A surface that shows one picture and never changes.
pub(crate) struct PictureSurface {
    pub(crate) surface: wl_surface::WlSurface,
    viewport: wp_viewport::WpViewport,
    buffer: wl_buffer::WlBuffer,
}

impl Drop for PictureSurface {
    fn drop(&mut self) {
        self.viewport.destroy();
        self.surface.destroy();
        self.buffer.destroy();
    }
}

impl PictureSurface {
    pub(crate) fn new(
        picture: &PointerPicture<'_>,
        size: (i32, i32),
        offset: (i32, i32),
        (globals, shm): (&Globals, &wl_shm::WlShm),
        qh: &QueueHandle<State>,
    ) -> Option<Self> {
        if picture.width == 0 || picture.height == 0 {
            return None;
        }
        let width = i32::try_from(picture.width).ok()?;
        let height = i32::try_from(picture.height).ok()?;
        let stride = width.checked_mul(4)?;
        let len = stride.checked_mul(height)?;
        if picture.premultiplied_rgba.len() != len as usize {
            return None;
        }
        let memory = memfd_create("adler-picture", MemfdFlags::CLOEXEC).ok()?;
        let argb: Vec<u8> = picture
            .premultiplied_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[red, green, blue, alpha]| [blue, green, red, alpha])
            .collect();
        std::fs::File::from(memory.try_clone().ok()?)
            .write_all(&argb)
            .ok()?;
        let pool = shm.create_pool(memory.as_fd(), len, qh, ());
        let buffer = pool.create_buffer(0, width, height, stride, wl_shm::Format::Argb8888, qh, ());
        pool.destroy();
        let surface = globals.compositor.create_surface(qh, ());
        let viewport = globals.viewporter.get_viewport(&surface, qh, ());
        viewport.set_destination(size.0, size.1);
        surface.attach(Some(&buffer), 0, 0);
        surface.offset(offset.0, offset.1);
        surface.damage_buffer(0, 0, width, height);
        surface.commit();
        Some(Self {
            surface,
            viewport,
            buffer,
        })
    }
}
