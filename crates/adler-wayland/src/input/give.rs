use std::io::Write;
use std::os::fd::AsFd;

use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::protocol::wl_data_device_manager::DndAction;
use wayland_client::protocol::{
    wl_buffer, wl_data_device, wl_data_device_manager, wl_data_source, wl_shm, wl_shm_pool,
    wl_surface,
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::wp::viewporter::client::wp_viewport;

use crate::state::State;
use crate::surface::pane::Globals;

const URI_LIST: &str = "text/uri-list";
const ICON_SIZE: i32 = 48;

pub struct DragIcon<'a> {
    pub width: u32,
    pub height: u32,
    pub premultiplied_rgba: &'a [u8],
}

struct Icon {
    surface: wl_surface::WlSurface,
    viewport: wp_viewport::WpViewport,
    buffer: wl_buffer::WlBuffer,
}

impl Drop for Icon {
    fn drop(&mut self) {
        self.viewport.destroy();
        self.surface.destroy();
        self.buffer.destroy();
    }
}

pub(crate) struct Given {
    source: wl_data_source::WlDataSource,
    uris: Vec<u8>,
    _icon: Option<Icon>,
}

impl Drop for Given {
    fn drop(&mut self) {
        self.source.destroy();
    }
}

pub(crate) struct Giving<'a> {
    pub(crate) globals: &'a Globals,
    pub(crate) manager: &'a wl_data_device_manager::WlDataDeviceManager,
    pub(crate) device: &'a wl_data_device::WlDataDevice,
    pub(crate) shm: &'a wl_shm::WlShm,
    pub(crate) origin: &'a wl_surface::WlSurface,
    pub(crate) serial: u32,
}

impl Giving<'_> {
    pub(crate) fn start(
        &self,
        uris: &[String],
        icon: Option<DragIcon<'_>>,
        qh: &QueueHandle<State>,
    ) -> Given {
        let source = self.manager.create_data_source(qh, ());
        source.offer(URI_LIST.to_owned());
        source.set_actions(DndAction::Copy);
        let icon = icon.and_then(|icon| self.icon(&icon, qh));
        self.device.start_drag(
            Some(&source),
            self.origin,
            icon.as_ref().map(|icon| &icon.surface),
            self.serial,
        );
        Given {
            source,
            uris: uris
                .iter()
                .flat_map(|uri| [uri.as_bytes(), b"\r\n"])
                .flatten()
                .copied()
                .collect(),
            _icon: icon,
        }
    }

    fn icon(&self, icon: &DragIcon<'_>, qh: &QueueHandle<State>) -> Option<Icon> {
        let stride = icon.width as i32 * 4;
        let len = stride * icon.height as i32;
        let memory = memfd_create("adler-drag-icon", MemfdFlags::CLOEXEC).ok()?;
        let argb: Vec<u8> = icon
            .premultiplied_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[red, green, blue, alpha]| [blue, green, red, alpha])
            .collect();
        std::fs::File::from(memory.try_clone().ok()?)
            .write_all(&argb)
            .ok()?;
        let pool = self.shm.create_pool(memory.as_fd(), len, qh, ());
        let buffer = pool.create_buffer(
            0,
            icon.width as i32,
            icon.height as i32,
            stride,
            wl_shm::Format::Argb8888,
            qh,
            (),
        );
        pool.destroy();
        let surface = self.globals.compositor.create_surface(qh, ());
        let viewport = self.globals.viewporter.get_viewport(&surface, qh, ());
        let (width, height) = fit(icon.width, icon.height);
        viewport.set_destination(width, height);
        surface.attach(Some(&buffer), 0, 0);
        surface.offset(-width / 2, -height / 2);
        surface.damage_buffer(0, 0, icon.width as i32, icon.height as i32);
        surface.commit();
        Some(Icon {
            surface,
            viewport,
            buffer,
        })
    }
}

fn fit(width: u32, height: u32) -> (i32, i32) {
    let longest = width.max(height).max(1) as f32;
    let scale = ICON_SIZE as f32 / longest;
    (
        ((width as f32 * scale).round() as i32).max(1),
        ((height as f32 * scale).round() as i32).max(1),
    )
}

impl Dispatch<wl_data_source::WlDataSource, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_data_source::WlDataSource,
        event: wl_data_source::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Send { mime_type, fd } if mime_type == URI_LIST => {
                if let Some(given) = &state.given {
                    let _ = std::fs::File::from(fd).write_all(&given.uris);
                }
            }
            wl_data_source::Event::Cancelled | wl_data_source::Event::DndFinished => {
                state.given = None;
            }
            _ => {}
        }
    }
}

delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: wl_shm_pool::WlShmPool);
