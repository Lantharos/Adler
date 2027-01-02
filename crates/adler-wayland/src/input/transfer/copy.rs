use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::ExtDataControlOfferV1,
    ext_data_control_source_v1::{self, ExtDataControlSourceV1},
};

use crate::state::State;

const MAX_CLIPBOARD_WRITERS: usize = 8;
static ACTIVE_WRITERS: AtomicUsize = AtomicUsize::new(0);

pub(crate) struct Clipboard {
    manager: ExtDataControlManagerV1,
    device: ExtDataControlDeviceV1,
    copied: Option<Copied>,
}

struct Copied {
    source: ExtDataControlSourceV1,
    mime: String,
    bytes: Arc<[u8]>,
}

impl Drop for Copied {
    fn drop(&mut self) {
        self.source.destroy();
    }
}

impl Clipboard {
    pub(crate) fn new(
        manager: ExtDataControlManagerV1,
        seat: &WlSeat,
        qh: &QueueHandle<State>,
    ) -> Self {
        let device = manager.get_data_device(seat, qh, ());
        Self {
            manager,
            device,
            copied: None,
        }
    }

    pub(crate) fn copy(&mut self, mime: &str, bytes: Vec<u8>, qh: &QueueHandle<State>) {
        let source = self.manager.create_data_source(qh, ());
        source.offer(mime.to_owned());
        self.device.set_selection(Some(&source));
        self.copied = Some(Copied {
            source,
            mime: mime.to_owned(),
            bytes: bytes.into(),
        });
    }
}

impl Dispatch<ExtDataControlManagerV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ExtDataControlManagerV1,
        _: <ExtDataControlManagerV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtDataControlDeviceV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtDataControlDeviceV1,
        event: ext_data_control_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_device_v1::Event::Selection { id: Some(offer) }
            | ext_data_control_device_v1::Event::PrimarySelection { id: Some(offer) } => {
                offer.destroy();
            }
            ext_data_control_device_v1::Event::Finished => state.clipboard = None,
            _ => {}
        }
    }

    event_created_child!(State, ExtDataControlDeviceV1, [
        ext_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ExtDataControlOfferV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ExtDataControlOfferV1,
        _: <ExtDataControlOfferV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtDataControlSourceV1, ()> for State {
    fn event(
        state: &mut Self,
        source: &ExtDataControlSourceV1,
        event: ext_data_control_source_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(clipboard) = state.clipboard.as_mut() else {
            return;
        };
        let Some(copied) = clipboard
            .copied
            .as_ref()
            .filter(|copied| &copied.source == source)
        else {
            return;
        };
        match event {
            ext_data_control_source_v1::Event::Send { mime_type, fd }
                if mime_type == copied.mime =>
            {
                let bytes = copied.bytes.clone();
                send(fd, || bytes);
            }
            ext_data_control_source_v1::Event::Cancelled => clipboard.copied = None,
            _ => {}
        }
    }
}

/// Writes bytes for another program on a thread of their own, where they may take a while to get.
pub(super) fn send<B: AsRef<[u8]>>(
    fd: std::os::fd::OwnedFd,
    bytes: impl FnOnce() -> B + Send + 'static,
) {
    let prev = ACTIVE_WRITERS.fetch_add(1, Ordering::AcqRel);
    if prev < MAX_CLIPBOARD_WRITERS {
        std::thread::spawn(move || {
            let _ = std::fs::File::from(fd).write_all(bytes().as_ref());
            ACTIVE_WRITERS.fetch_sub(1, Ordering::Release);
        });
    } else {
        ACTIVE_WRITERS.fetch_sub(1, Ordering::Release);
    }
}
