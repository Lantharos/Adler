use std::sync::Arc;

use wayland_client::protocol::wl_data_device_manager::DndAction;
use wayland_client::protocol::{
    wl_data_device, wl_data_device_manager, wl_data_source, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};

use super::copy::send;
use super::selection::{TEXT, URIS};
use crate::state::State;
use crate::surface::pane::Globals;
use crate::surface::picture::{PictureSurface, PointerPicture};

const ICON_SIZE: i32 = 48;

/// How many pixels a side of the icon under the pointer needs.
pub const DRAG_ICON_PIXELS: f32 = 2.0 * ICON_SIZE as f32;

/// Reads a text that another program wants, on any thread.
pub type ReadText = Arc<dyn Fn() -> String + Send + Sync>;

/// What someone drags out of a window.
pub(crate) enum Goods {
    /// A list of files, as other programs read it.
    Files(Arc<[u8]>),
    Text(ReadText),
}

impl Goods {
    pub(crate) fn files(uris: &[String]) -> Self {
        let lines = uris.iter().flat_map(|uri| [uri.as_bytes(), b"\r\n"]);
        Self::Files(lines.flatten().copied().collect())
    }

    fn mimes(&self) -> &'static [&'static str] {
        match self {
            Self::Files(_) => &[URIS],
            Self::Text(_) => TEXT,
        }
    }
}

pub(crate) struct Given {
    source: wl_data_source::WlDataSource,
    goods: Goods,
    _icon: Option<PictureSurface>,
}

impl Drop for Given {
    fn drop(&mut self) {
        self.source.destroy();
    }
}

impl Given {
    pub(super) fn files(&self) -> Option<Arc<[u8]>> {
        match &self.goods {
            Goods::Files(uris) => Some(uris.clone()),
            Goods::Text(_) => None,
        }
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
        goods: Goods,
        icon: Option<PointerPicture<'_>>,
        qh: &QueueHandle<State>,
    ) -> Given {
        let source = self.manager.create_data_source(qh, ());
        for mime in goods.mimes() {
            source.offer((*mime).to_owned());
        }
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
            goods,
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
            wl_data_source::Event::Send { mime_type, fd } => {
                match pending.as_ref().map(|given| &given.goods) {
                    Some(goods) if !goods.mimes().contains(&&*mime_type) => {}
                    Some(Goods::Files(uris)) => {
                        let uris = uris.clone();
                        send(fd, || uris);
                    }
                    Some(Goods::Text(read)) => {
                        let read = read.clone();
                        send(fd, move || read());
                    }
                    None => {}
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
