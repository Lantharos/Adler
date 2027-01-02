use std::collections::HashMap;
use std::os::fd::BorrowedFd;
use std::sync::Arc;

use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_data_device_manager::DndAction;
use wayland_client::protocol::{wl_data_device, wl_data_device_manager, wl_data_offer};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop, event_created_child,
};

use super::give::Given;
use super::incoming::{Incoming, Transfer};
use super::selection::{FILES, URIS, text_among};
use crate::input::{Asker, DropKind, InputEvent, Offered};
use crate::state::State;
use crate::surface::pane::SurfaceId;

const MAX_OFFERED: usize = 64;

struct Hovering {
    offer: wl_data_offer::WlDataOffer,
    serial: u32,
    surface: SurfaceId,
    files: bool,
    text: Option<&'static str>,
    accepted: Option<DropKind>,
}

impl Hovering {
    fn offered(&self) -> Option<Offered> {
        let offered = Offered {
            files: self.files,
            text: self.text.is_some(),
        };
        (offered.files || offered.text).then_some(offered)
    }

    fn mime(&self, kind: DropKind) -> Option<&'static str> {
        match kind {
            DropKind::Files => self.files.then_some(URIS),
            DropKind::Text => self.text,
        }
    }
}

pub(crate) struct Drops {
    pub(crate) manager: wl_data_device_manager::WlDataDeviceManager,
    pub(crate) device: wl_data_device::WlDataDevice,
    offered: HashMap<ObjectId, Vec<String>>,
    hovering: Option<Hovering>,
    pub(super) incoming: Incoming,
    selection: Option<wl_data_offer::WlDataOffer>,
}

impl Drops {
    pub(crate) fn new(
        manager: wl_data_device_manager::WlDataDeviceManager,
        device: wl_data_device::WlDataDevice,
    ) -> Self {
        Self {
            manager,
            device,
            offered: HashMap::new(),
            hovering: None,
            incoming: Incoming::default(),
            selection: None,
        }
    }

    /// Says what would become of what is dragged, if it was dropped here.
    pub(crate) fn accept(&mut self, accepted: Option<DropKind>) {
        let Some(hovering) = self.hovering.as_mut() else {
            return;
        };
        if hovering.accepted != accepted {
            hovering.accepted = accepted;
            let mime = accepted.and_then(|kind| hovering.mime(kind));
            hovering
                .offer
                .accept(hovering.serial, mime.map(str::to_owned));
        }
    }

    pub(crate) fn pipe(&self) -> Option<BorrowedFd<'_>> {
        self.incoming.pipe()
    }

    pub(crate) fn read(&mut self, given: bool, input: &mut Vec<InputEvent>) {
        let Some((transfer, data)) = self.incoming.read() else {
            return;
        };
        if let Transfer::Drop(offer, _) | Transfer::DropText(offer) = &transfer {
            if offer.version() >= 3 {
                offer.finish();
            }
            self.forget(offer);
        }
        let text = data.and_then(|data| String::from_utf8(data).ok());
        input.push(match (transfer, text) {
            (Transfer::Paste(asker, mime), text) => {
                let mime = if text.is_some() { mime } else { String::new() };
                InputEvent::Pasted(asker, mime, text.unwrap_or_default())
            }
            (Transfer::DropText(_), Some(text)) => InputEvent::TextDropped(text, given),
            (Transfer::Drop(_, local), Some(text)) => {
                let uris = text
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty() && !line.starts_with('#'))
                    .map(str::to_owned)
                    .collect();
                InputEvent::FilesDropped(uris, local.as_deref() == Some(text.as_bytes()))
            }
            (_, None) => InputEvent::DropLeft,
        });
    }

    fn forget(&mut self, offer: &wl_data_offer::WlDataOffer) {
        self.offered.remove(&offer.id());
        offer.destroy();
    }

    fn enter(
        &mut self,
        offer: wl_data_offer::WlDataOffer,
        serial: u32,
        surface: SurfaceId,
    ) -> Option<Offered> {
        let mimes = self.offered.get(&offer.id());
        let hovering = Hovering {
            files: mimes.is_some_and(|mimes| mimes.iter().any(|mime| mime == URIS)),
            text: mimes.and_then(|mimes| text_among(mimes)),
            offer,
            serial,
            surface,
            accepted: None,
        };
        let offered = hovering.offered();
        if offered.is_some() && hovering.offer.version() >= 3 {
            hovering.offer.set_actions(DndAction::Copy, DndAction::Copy);
        }
        hovering.offer.accept(serial, None);
        if let Some(previous) = self.hovering.replace(hovering) {
            self.forget(&previous.offer);
        }
        offered
    }

    fn leave(&mut self) -> bool {
        let Some(hovering) = self.hovering.take() else {
            return false;
        };
        self.forget(&hovering.offer);
        hovering.offered().is_some()
    }

    fn drop_here(&mut self, local: Option<Arc<[u8]>>) -> bool {
        let Some(hovering) = self.hovering.take() else {
            return false;
        };
        let (kind, offer) = (hovering.accepted, &hovering.offer);
        let taken = kind.and_then(|kind| Some((kind, hovering.mime(kind)?)));
        let started = taken.is_some_and(|(kind, mime)| {
            let transfer = match kind {
                DropKind::Files => Transfer::Drop(offer.clone(), local),
                DropKind::Text => Transfer::DropText(offer.clone()),
            };
            self.incoming
                .start(transfer, |pipe| offer.receive(mime.to_owned(), pipe))
        });
        if !started {
            self.forget(offer);
        }
        started
    }

    fn mime(&self, files: bool) -> Option<&'static str> {
        let offered = self.offered.get(&self.selection.as_ref()?.id())?;
        if !files {
            return text_among(offered);
        }
        [FILES, URIS]
            .into_iter()
            .find(|files| offered.iter().any(|mime| mime == files))
    }

    /// Asks for what was copied last. Says whether that is files or text, whichever is asked for.
    pub(crate) fn paste(&mut self, asker: Asker, files: bool) -> bool {
        let (Some(offer), Some(mime)) = (&self.selection, self.mime(files)) else {
            return false;
        };
        self.incoming
            .start(Transfer::Paste(asker, mime.to_owned()), |pipe| {
                offer.receive(mime.to_owned(), pipe)
            })
    }

    fn select(&mut self, offer: Option<wl_data_offer::WlDataOffer>) {
        if let Some(previous) = std::mem::replace(&mut self.selection, offer) {
            self.forget(&previous);
        }
    }
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for State {
    fn event(
        state: &mut Self,
        device: &wl_data_device::WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let (drops, input, given) = if state
            .agent
            .drops
            .as_ref()
            .is_some_and(|d| d.device == *device)
        {
            (
                &mut state.agent.drops,
                &mut state.changes.agent_input,
                &state.agent.given,
            )
        } else {
            (&mut state.drops, &mut state.input, &state.given)
        };
        let Some(drops) = drops.as_mut() else {
            return;
        };
        match event {
            wl_data_device::Event::DataOffer { id } => {
                if drops.offered.len() >= MAX_OFFERED {
                    let keep_hover = drops.hovering.as_ref().map(|h| h.offer.id());
                    let keep_sel = drops.selection.as_ref().map(|s| s.id());
                    drops.offered.retain(|key, _| {
                        Some(key) == keep_hover.as_ref() || Some(key) == keep_sel.as_ref()
                    });
                }
                drops.offered.insert(id.id(), Vec::new());
            }
            wl_data_device::Event::Enter {
                serial,
                surface,
                x,
                y,
                id: Some(offer),
            } => {
                let surface = state
                    .surface_ids
                    .get(&surface.id())
                    .copied()
                    .unwrap_or(SurfaceId::MAIN);
                if let Some(offered) = drops.enter(offer, serial, surface) {
                    input.push(InputEvent::DropMoved {
                        offered,
                        surface,
                        x: x as f32,
                        y: y as f32,
                    });
                }
            }
            wl_data_device::Event::Motion { x, y, .. } => {
                if let Some(hovering) = &drops.hovering
                    && let Some(offered) = hovering.offered()
                {
                    input.push(InputEvent::DropMoved {
                        offered,
                        surface: hovering.surface,
                        x: x as f32,
                        y: y as f32,
                    });
                }
            }
            wl_data_device::Event::Leave => {
                if drops.leave() {
                    input.push(InputEvent::DropLeft);
                }
            }
            wl_data_device::Event::Drop => {
                let offered = drops.hovering.as_ref().and_then(Hovering::offered);
                let files = given.as_ref().and_then(Given::files);
                if !drops.drop_here(files) && offered.is_some() {
                    input.push(InputEvent::DropLeft);
                }
            }
            wl_data_device::Event::Selection { id } => {
                drops.select(id);
                input.push(InputEvent::FileSelection(drops.mime(true).is_some()));
            }
            _ => {}
        }
    }

    event_created_child!(State, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
    ]);
}

impl Dispatch<wl_data_offer::WlDataOffer, ()> for State {
    fn event(
        state: &mut Self,
        offer: &wl_data_offer::WlDataOffer,
        event: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event
            && let Some(mime_types) = state
                .drops
                .as_mut()
                .into_iter()
                .chain(state.agent.drops.as_mut())
                .find_map(|drops| drops.offered.get_mut(&offer.id()))
        {
            mime_types.push(mime_type);
        }
    }
}

delegate_noop!(State: wl_data_device_manager::WlDataDeviceManager);
