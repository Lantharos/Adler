use crate::{Event, PointerEvent, Scene, SurfaceId, Window};
use accesskit::{Action, ActionRequest, NodeId, TreeUpdate};
use accesskit_unix::Adapter;
use std::{
    collections::HashMap,
    io,
    os::{
        fd::{AsFd, BorrowedFd},
        unix::net::UnixDatagram,
    },
};

const CLICK: u8 = 0;
const FOCUS: u8 = 1;

struct Handler(UnixDatagram);
impl accesskit::ActivationHandler for Handler {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let _ = self.0.send(&[]);
        None
    }
}
impl accesskit::ActionHandler for Handler {
    fn do_action(&mut self, request: ActionRequest) {
        if request.target_tree != accesskit::TreeId::ROOT {
            return;
        }
        let kind = match request.action {
            Action::Click => CLICK,
            Action::Focus => FOCUS,
            _ => return,
        };
        let mut message = [kind; 9];
        message[..8].copy_from_slice(&request.target_node.0.to_ne_bytes());
        let _ = self.0.send(&message);
    }
}
impl accesskit::DeactivationHandler for Handler {
    fn deactivate_accessibility(&mut self) {
        let _ = self.0.send(&[0]);
    }
}

pub(crate) struct Bridge {
    adapter: Adapter,
    incoming: UnixDatagram,
    pub(crate) title: String,
    previous: HashMap<NodeId, accesskit::Node>,
    focused: bool,
}

impl Bridge {
    pub(crate) fn new(title: String) -> io::Result<Self> {
        let (incoming, tx) = UnixDatagram::pair()?;
        incoming.set_nonblocking(true)?;
        tx.set_nonblocking(true)?;
        let adapter = Adapter::new(
            Handler(tx.try_clone()?),
            Handler(tx.try_clone()?),
            Handler(tx),
        );
        Ok(Self {
            adapter,
            incoming,
            title,
            previous: HashMap::new(),
            focused: false,
        })
    }

    pub(crate) fn requests(&self) -> BorrowedFd<'_> {
        self.incoming.as_fd()
    }

    pub(crate) fn dispatch(
        &mut self,
        scene: &Scene,
        window: &Window,
        events: &mut Vec<Event>,
    ) -> io::Result<()> {
        let mut bytes = [0; 9];
        loop {
            match self.incoming.recv(&mut bytes) {
                Ok(0) => {
                    self.previous.clear();
                    self.update(scene, window);
                }
                Ok(1) => self.previous.clear(),
                Ok(9) => {
                    let [id @ .., kind] = bytes;
                    let id = NodeId(u64::from_ne_bytes(id));
                    let tree =
                        scene.accessible_tree(&self.title, window.logical_size(SurfaceId::MAIN));
                    match tree.actions.get(&id) {
                        Some(&node) if kind == FOCUS => events.push(Event::Focus(node)),
                        Some(&node) if scene.clickable_at_center(node) => {
                            events.push(Event::Pointer(PointerEvent::Click(node)));
                        }
                        _ => {}
                    }
                }
                Ok(_) => unreachable!(),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(e) => return Err(e),
            }
        }
    }

    pub(crate) fn focus(&mut self, window: &Window) {
        let focused = window.keyboard_surface().is_some();
        if self.focused != focused {
            self.focused = focused;
            self.adapter.update_window_focus_state(focused);
        }
    }

    pub(crate) fn update(&mut self, scene: &Scene, window: &Window) {
        let size = window.logical_size(SurfaceId::MAIN);
        self.adapter.update_if_active(|| {
            let mut update = scene.accessible_tree(&self.title, size).update;
            let current = update.nodes.iter().cloned().collect();
            if !self.previous.is_empty() {
                update.tree = None;
                update
                    .nodes
                    .retain(|(key, node)| self.previous.get(key) != Some(node));
            }
            self.previous = current;
            update
        });
    }
}
