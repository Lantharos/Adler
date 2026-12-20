use std::collections::HashMap;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};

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

const URI_LIST: &str = "text/uri-list";
const READ_CHUNK: usize = 16 * 1024;
const MAX_DROP_BYTES: usize = 4 * 1024 * 1024;
const MAX_OFFERED: usize = 64;

struct Hovering {
    offer: wl_data_offer::WlDataOffer,
    serial: u32,
    surface: SurfaceId,
    files: bool,
    accepted: bool,
}

struct Receiving {
    offer: wl_data_offer::WlDataOffer,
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
                .accept(hovering.serial, accept.then(|| URI_LIST.to_owned()));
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
        let mut overflow = false;
        loop {
            match rustix::io::read(&receiving.pipe, &mut chunk) {
                Ok(0) => break,
                Ok(read) => {
                    if receiving.data.len() + read > MAX_DROP_BYTES {
                        overflow = true;
                        break;
                    }
                    receiving.data.extend_from_slice(&chunk[..read]);
                }
                Err(Errno::AGAIN) => return,
                Err(_) => break,
            }
        }
        let receiving = self.receiving.take().expect("checked above");
        if receiving.offer.version() >= 3 {
            receiving.offer.finish();
        }
        self.forget(&receiving.offer);
        if overflow {
            return;
        }
        let uris = String::from_utf8_lossy(&receiving.data)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(str::to_owned)
            .collect();
        input.push(InputEvent::FilesDropped(uris));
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
            .is_some_and(|mime_types| mime_types.iter().any(|mime_type| mime_type == URI_LIST));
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

    fn drop_here(&mut self) -> bool {
        let Some(hovering) = self.hovering.take() else {
            return false;
        };
        if !hovering.accepted {
            self.forget(&hovering.offer);
            return false;
        }
        let Ok((pipe, writer)) = pipe_with(PipeFlags::CLOEXEC) else {
            self.forget(&hovering.offer);
            return false;
        };
        if fcntl_setfl(&pipe, OFlags::NONBLOCK).is_err() {
            self.forget(&hovering.offer);
            return false;
        }
        hovering.offer.receive(URI_LIST.to_owned(), writer.as_fd());
        self.receiving = Some(Receiving {
            offer: hovering.offer,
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
        let (drops, input) = if state
            .agent
            .drops
            .as_ref()
            .is_some_and(|d| d.device == *device)
        {
            (&mut state.agent.drops, &mut state.changes.agent_input)
        } else {
            (&mut state.drops, &mut state.input)
        };
        let Some(drops) = drops.as_mut() else {
            return;
        };
        match event {
            wl_data_device::Event::DataOffer { id } => {
                if drops.offered.len() >= MAX_OFFERED {
                    let keep_hover = drops.hovering.as_ref().map(|h| h.offer.id());
                    let keep_recv = drops.receiving.as_ref().map(|r| r.offer.id());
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
                if !drops.drop_here() && files {
                    input.push(InputEvent::DropLeft);
                }
            }
            wl_data_device::Event::Selection { id } => drops.select(id),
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
