//! The text that was selected last in any window, which a middle click pastes.

use std::collections::HashMap;

use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop, event_created_child,
};
use wayland_protocols::wp::primary_selection::zv1::client::{
    zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1,
    zwp_primary_selection_device_v1::{self, ZwpPrimarySelectionDeviceV1},
    zwp_primary_selection_offer_v1::{self, ZwpPrimarySelectionOfferV1},
    zwp_primary_selection_source_v1::{self, ZwpPrimarySelectionSourceV1},
};

use super::copy::send;
use super::drop::Drops;
use super::give::ReadText;
use super::incoming::Transfer;
use super::selection::{TEXT, text_among};
use crate::input::Asker;
use crate::state::State;

pub(crate) struct Primary {
    manager: ZwpPrimarySelectionDeviceManagerV1,
    device: ZwpPrimarySelectionDeviceV1,
    offered: HashMap<ObjectId, Vec<String>>,
    selection: Option<ZwpPrimarySelectionOfferV1>,
}

impl Primary {
    pub(crate) fn new(
        manager: ZwpPrimarySelectionDeviceManagerV1,
        seat: &WlSeat,
        qh: &QueueHandle<State>,
    ) -> Self {
        let device = manager.get_device(seat, qh, ());
        Self {
            manager,
            device,
            offered: HashMap::new(),
            selection: None,
        }
    }

    pub(crate) fn offer(&self, read: ReadText, serial: u32, qh: &QueueHandle<State>) {
        let source = self.manager.create_source(qh, Selected(read));
        for mime in TEXT {
            source.offer((*mime).to_owned());
        }
        self.device.set_selection(Some(&source), serial);
    }

    pub(crate) fn paste(&self, asker: Asker, drops: &mut Drops) -> bool {
        let Some(offer) = &self.selection else {
            return false;
        };
        let mimes = self.offered.get(&offer.id());
        let Some(mime) = mimes.and_then(|mimes| text_among(mimes)) else {
            return false;
        };
        drops
            .incoming
            .start(Transfer::Paste(asker, mime.to_owned()), |pipe| {
                offer.receive(mime.to_owned(), pipe)
            })
    }
}

/// What this program has selected.
pub(crate) struct Selected(ReadText);

impl Dispatch<ZwpPrimarySelectionDeviceV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwpPrimarySelectionDeviceV1,
        event: zwp_primary_selection_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(primary) = &mut state.primary else {
            return;
        };
        match event {
            zwp_primary_selection_device_v1::Event::DataOffer { offer } => {
                primary.offered.insert(offer.id(), Vec::new());
            }
            zwp_primary_selection_device_v1::Event::Selection { id } => {
                if let Some(previous) = std::mem::replace(&mut primary.selection, id) {
                    primary.offered.remove(&previous.id());
                    previous.destroy();
                }
            }
            _ => {}
        }
    }

    event_created_child!(State, ZwpPrimarySelectionDeviceV1, [
        zwp_primary_selection_device_v1::EVT_DATA_OFFER_OPCODE => (ZwpPrimarySelectionOfferV1, ()),
    ]);
}

impl Dispatch<ZwpPrimarySelectionOfferV1, ()> for State {
    fn event(
        state: &mut Self,
        offer: &ZwpPrimarySelectionOfferV1,
        event: zwp_primary_selection_offer_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_primary_selection_offer_v1::Event::Offer { mime_type } = event
            && let Some(primary) = &mut state.primary
            && let Some(mimes) = primary.offered.get_mut(&offer.id())
        {
            mimes.push(mime_type);
        }
    }
}

impl Dispatch<ZwpPrimarySelectionSourceV1, Selected> for State {
    fn event(
        _: &mut Self,
        source: &ZwpPrimarySelectionSourceV1,
        event: zwp_primary_selection_source_v1::Event,
        Selected(read): &Selected,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_primary_selection_source_v1::Event::Send { mime_type, fd }
                if TEXT.contains(&&*mime_type) =>
            {
                let read = read.clone();
                send(fd, move || read());
            }
            zwp_primary_selection_source_v1::Event::Cancelled => source.destroy(),
            _ => {}
        }
    }
}

delegate_noop!(State: ZwpPrimarySelectionDeviceManagerV1);
