use crate::{Error, Event, PointerEvent, Scene, SurfaceId, Wake, Window};
use accesskit::{Action, ActionRequest, NodeId, TreeUpdate};
use accesskit_unix::Adapter;
use std::{
    collections::HashMap,
    io,
    os::{fd::AsFd, unix::net::UnixDatagram},
};

struct Handler(UnixDatagram);
impl accesskit::ActivationHandler for Handler {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let _ = self.0.send(&[]);
        None
    }
}
impl accesskit::ActionHandler for Handler {
    fn do_action(&mut self, request: ActionRequest) {
        if request.action == Action::Click && request.target_tree == accesskit::TreeId::ROOT {
            let _ = self.0.send(&request.target_node.0.to_ne_bytes());
        }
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

    pub(crate) fn wait(
        &self,
        window: &mut Window,
        wake: Wake<'_>,
    ) -> Result<(adler_wayland::Changes, bool), Error> {
        let index = wake.fds.len();
        let mut changes = window.wait(Wake {
            deadline: wake.deadline,
            fds: wake
                .fds
                .iter()
                .copied()
                .chain([self.incoming.as_fd()])
                .collect(),
        })?;
        let ready = changes.ready.last() == Some(&index);
        if ready {
            changes.ready.pop();
        }
        Ok((changes, ready))
    }

    pub(crate) fn dispatch(
        &mut self,
        scene: &Scene,
        window: &Window,
        events: &mut Vec<Event>,
    ) -> io::Result<()> {
        let mut bytes = [0; 8];
        loop {
            match self.incoming.recv(&mut bytes) {
                Ok(0) => {
                    self.previous.clear();
                    self.update(scene, window);
                }
                Ok(1) => self.previous.clear(),
                Ok(8) => {
                    let id = NodeId(u64::from_ne_bytes(bytes));
                    let tree =
                        scene.accessible_tree(&self.title, window.logical_size(SurfaceId::MAIN));
                    if let Some(&node) = tree.actions.get(&id)
                        && scene.clickable_at_center(node)
                    {
                        events.push(Event::Pointer(PointerEvent::Click(node)));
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
