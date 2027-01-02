use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use wayland_client::protocol::wl_data_device_manager::DndAction;
use wayland_client::protocol::{
    wl_data_device, wl_data_device_manager, wl_data_source, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};

use crate::state::State;
use crate::surface::pane::Globals;
use crate::surface::picture::{PictureSurface, PointerPicture};

const URI_LIST: &str = "text/uri-list";
const ICON_SIZE: i32 = 48;
const MAX_SEND_THREADS: usize = 8;

static ACTIVE_SENDS: AtomicUsize = AtomicUsize::new(0);

/// How many pixels a side of the icon under the pointer needs.
pub const DRAG_ICON_PIXELS: f32 = 2.0 * ICON_SIZE as f32;

pub(crate) struct Given {
    source: wl_data_source::WlDataSource,
    pub(super) uris: Arc<[u8]>,
    _icon: Option<PictureSurface>,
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
        icon: Option<PointerPicture<'_>>,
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

    fn icon(&self, icon: &PointerPicture<'_>, qh: &QueueHandle<State>) -> Option<PictureSurface> {
        let size = fit(icon.width, icon.height);
        let offset = (-size.0 / 2, -size.1 / 2);
        PictureSurface::new(icon, size, offset, (self.globals, self.shm), qh)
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
