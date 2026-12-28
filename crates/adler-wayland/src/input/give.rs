use std::io::Write;
use std::os::fd::AsFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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
const MAX_SEND_THREADS: usize = 8;

static ACTIVE_SENDS: AtomicUsize = AtomicUsize::new(0);

pub struct DragIcon<'a> {
    pub width: u32,
    pub height: u32,
    pub premultiplied_rgba: &'a [u8],
}

impl DragIcon<'_> {
    pub const PIXELS: f32 = 2.0 * ICON_SIZE as f32;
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
    pub(super) uris: Arc<[u8]>,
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
                .collect::<Vec<_>>()
                .into(),
            _icon: icon,
        }
    }

    fn icon(&self, icon: &DragIcon<'_>, qh: &QueueHandle<State>) -> Option<Icon> {
        if icon.width == 0 || icon.height == 0 {
            return None;
        }
        let width = i32::try_from(icon.width).ok()?;
        let height = i32::try_from(icon.height).ok()?;
        let stride = width.checked_mul(4)?;
        let len = stride.checked_mul(height)?;
        if icon.premultiplied_rgba.len() != len as usize {
            return None;
        }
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
        let buffer = pool.create_buffer(0, width, height, stride, wl_shm::Format::Argb8888, qh, ());
        pool.destroy();
        let surface = self.globals.compositor.create_surface(qh, ());
        let viewport = self.globals.viewporter.get_viewport(&surface, qh, ());
        let (dest_w, dest_h) = fit(icon.width, icon.height);
        viewport.set_destination(dest_w, dest_h);
        surface.attach(Some(&buffer), 0, 0);
        surface.offset(-dest_w / 2, -dest_h / 2);
        surface.damage_buffer(0, 0, width, height);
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
        source: &wl_data_source::WlDataSource,
        event: wl_data_source::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let pending = if state
            .agent
            .given
            .as_ref()
            .is_some_and(|g| g.source == *source)
        {
            &mut state.agent.given
        } else {
            &mut state.given
        };
        if pending.as_ref().is_none_or(|g| g.source != *source) {
            return;
        }
        match event {
            wl_data_source::Event::Send { mime_type, fd } if mime_type == URI_LIST => {
                if let Some(given) = pending.as_ref() {
                    let prev = ACTIVE_SENDS.fetch_add(1, Ordering::AcqRel);
                    if prev < MAX_SEND_THREADS {
                        let uris = given.uris.clone();
                        std::thread::spawn(move || {
                            let _ = std::fs::File::from(fd).write_all(&uris);
                            ACTIVE_SENDS.fetch_sub(1, Ordering::Release);
                        });
                    } else {
                        ACTIVE_SENDS.fetch_sub(1, Ordering::Release);
                    }
                }
            }
            wl_data_source::Event::Cancelled | wl_data_source::Event::DndFinished => {
                *pending = None;
            }
            _ => {}
        }
    }
}

delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: wl_shm_pool::WlShmPool);
