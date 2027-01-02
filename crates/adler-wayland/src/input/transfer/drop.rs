use std::collections::HashMap;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::sync::Arc;

use rustix::fs::{OFlags, fcntl_setfl};
use rustix::io::Errno;
use rustix::pipe::{PipeFlags, pipe_with};
use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_data_device_manager::DndAction;
use wayland_client::protocol::{wl_data_device, wl_data_device_manager, wl_data_offer};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop, event_created_child,
};

use crate::input::InputEvent;
use crate::state::State;
use crate::surface::pane::SurfaceId;

use super::selection::{FILES, TEXT, URIS};
const READ_CHUNK: usize = 16 * 1024;
const MAX_TRANSFER_BYTES: usize = 4 * 1024 * 1024;
const MAX_OFFERED: usize = 64;

fn receive(offer: &wl_data_offer::WlDataOffer, mime: &str) -> Option<OwnedFd> {
    let (pipe, writer) = pipe_with(PipeFlags::CLOEXEC).ok()?;
    fcntl_setfl(&pipe, OFlags::NONBLOCK).ok()?;
    offer.receive(mime.to_owned(), writer.as_fd());
    Some(pipe)
}

struct Hovering {
    offer: wl_data_offer::WlDataOffer,
    serial: u32,
    surface: SurfaceId,
    files: bool,
    accepted: bool,
}

enum Transfer {
    Drop(wl_data_offer::WlDataOffer, Option<Arc<[u8]>>),
    Paste(u32, String),
}

struct Receiving {
    transfer: Transfer,
    pipe: OwnedFd,
    data: Vec<u8>,
}

pub(crate) struct Drops {
    pub(crate) manager: wl_data_device_manager::WlDataDeviceManager,
    pub(crate) device: wl_data_device::WlDataDevice,
    offered: HashMap<ObjectId, Vec<String>>,
    hovering: Option<Hovering>,
    receiving: Option<Receiving>,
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
            receiving: None,
            selection: None,
        }
    }

    pub(crate) fn accept(&mut self, accept: bool) {
        let Some(hovering) = self.hovering.as_mut().filter(|hovering| hovering.files) else {
            return;
        };
        if hovering.accepted != accept {
            hovering.accepted = accept;
            hovering
                .offer
                .accept(hovering.serial, accept.then(|| URIS.to_owned()));
        }
    }

    pub(crate) fn pipe(&self) -> Option<BorrowedFd<'_>> {
        self.receiving
            .as_ref()
            .map(|receiving| receiving.pipe.as_fd())
    }

    pub(crate) fn read(&mut self, input: &mut Vec<InputEvent>) {
        let Some(receiving) = self.receiving.as_mut() else {
            return;
        };
        let mut chunk = [0; READ_CHUNK];
        let mut failed = false;
        loop {
            match rustix::io::read(&receiving.pipe, &mut chunk) {
                Ok(0) => break,
                Ok(read) => {
                    if receiving.data.len() + read > MAX_TRANSFER_BYTES {
                        failed = true;
                        break;
                    }
                    receiving.data.extend_from_slice(&chunk[..read]);
                }
                Err(Errno::AGAIN) => return,
                Err(_) => {
                    failed = true;
                    break;
                }
            }
        }
        let receiving = self.receiving.take().expect("checked above");
        let internal = match receiving.transfer {
            Transfer::Drop(offer, local) => {
                if offer.version() >= 3 {
                    offer.finish();
                }
                self.forget(&offer);
                local.as_deref() == Some(receiving.data.as_slice())
            }
            Transfer::Paste(id, mime) => {
                if !failed && let Ok(text) = String::from_utf8(receiving.data) {
                    input.push(InputEvent::Pasted(id, mime, text));
                } else {
                    input.push(InputEvent::Pasted(id, String::new(), String::new()));
                }
                return;
            }
        };
        if failed {
            return;
        }
        let uris = String::from_utf8_lossy(&receiving.data)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(str::to_owned)
            .collect();
        input.push(InputEvent::FilesDropped(uris, internal));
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
    ) -> bool {
        let files = self
            .offered
            .get(&offer.id())
            .is_some_and(|mime_types| mime_types.iter().any(|mime_type| mime_type == URIS));
        if files && offer.version() >= 3 {
            offer.set_actions(DndAction::Copy, DndAction::Copy);
        }
        offer.accept(serial, None);
        if let Some(previous) = self.hovering.take() {
            self.forget(&previous.offer);
        }
        self.hovering = Some(Hovering {
            offer,
            serial,
            surface,
            files,
            accepted: false,
        });
        files
    }

    fn leave(&mut self) -> bool {
        let Some(hovering) = self.hovering.take() else {
            return false;
        };
        self.forget(&hovering.offer);
        hovering.files
    }

    fn drop_here(&mut self, local: Option<Arc<[u8]>>) -> bool {
        let Some(hovering) = self.hovering.take() else {
            return false;
        };
        if !hovering.accepted || self.receiving.is_some() {
            self.forget(&hovering.offer);
            return false;
        }
        let Some(pipe) = receive(&hovering.offer, URIS) else {
            self.forget(&hovering.offer);
            return false;
        };
        self.receiving = Some(Receiving {
            transfer: Transfer::Drop(hovering.offer, local),
            pipe,
            data: Vec::new(),
        });
        true
    }

    fn mime(&self, files: bool) -> Option<&'static str> {
        let offered = self.offered.get(&self.selection.as_ref()?.id())?;
        let choices = if files { &[FILES, URIS][..] } else { TEXT };
        choices
            .iter()
            .copied()
            .find(|t| offered.iter().any(|m| m == t))
    }

    pub(crate) fn paste(&mut self, id: u32, files: bool) -> bool {
        let (Some(offer), Some(mime)) = (&self.selection, self.mime(files)) else {
            return false;
        };
        if self.receiving.is_some() {
            return false;
        }
        let Some(pipe) = receive(offer, mime) else {
            return false;
        };
        self.receiving = Some(Receiving {
            transfer: Transfer::Paste(id, mime.to_owned()),
            pipe,
            data: Vec::new(),
        });
        true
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
                    let keep_recv = drops.receiving.as_ref().and_then(|r| match &r.transfer {
                        Transfer::Drop(offer, _) => Some(offer.id()),
                        _ => None,
                    });
                    let keep_sel = drops.selection.as_ref().map(|s| s.id());
                    drops.offered.retain(|key, _| {
                        Some(key) == keep_hover.as_ref()
                            || Some(key) == keep_recv.as_ref()
                            || Some(key) == keep_sel.as_ref()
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
                if drops.enter(offer, serial, surface) {
                    input.push(InputEvent::DropMoved {
                        surface,
                        x: x as f32,
                        y: y as f32,
                    });
                }
            }
            wl_data_device::Event::Motion { x, y, .. } => {
                if let Some(hovering) = drops.hovering.as_ref().filter(|hovering| hovering.files) {
                    input.push(InputEvent::DropMoved {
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
                let files = drops
                    .hovering
                    .as_ref()
                    .is_some_and(|hovering| hovering.files);
                if !drops.drop_here(given.as_ref().map(|g| g.uris.clone())) && files {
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
