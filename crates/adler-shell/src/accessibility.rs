use std::collections::HashMap;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use accesskit::{Action, ActionData, ActionRequest, NodeId, TreeUpdate};
use accesskit_unix::Adapter;
use adler_scene::{ReadPlace, read_place};
use rustix::event::{EventfdFlags, eventfd};

use crate::{Event, PointerEvent, Scene, SurfaceId, Window};

/// What a screen reader wants.
enum Wanted {
    Everything,
    Nothing,
    Click(NodeId),
    Focus(NodeId),
    Select(NodeId, [ReadPlace; 2]),
    Replace(NodeId, Box<str>),
}

impl Wanted {
    fn from(request: ActionRequest) -> Option<Self> {
        let node = request.target_node;
        match (request.action, request.data) {
            _ if request.target_tree != accesskit::TreeId::ROOT => None,
            (Action::Click, _) => Some(Self::Click(node)),
            (Action::Focus, _) => Some(Self::Focus(node)),
            (Action::SetTextSelection, Some(ActionData::SetTextSelection(selection))) => {
                let places = [selection.anchor, selection.focus];
                Some(Self::Select(node, places.map(|place| read_place(&place))))
            }
            (Action::ReplaceSelectedText, Some(ActionData::Value(text))) => {
                Some(Self::Replace(node, text))
            }
            _ => None,
        }
    }
}

#[derive(Clone)]
struct Handler {
    wanted: Sender<Wanted>,
    wake: Arc<OwnedFd>,
}

impl Handler {
    fn want(&self, wanted: Wanted) {
        if self.wanted.send(wanted).is_ok() {
            let _ = rustix::io::write(&self.wake, &1u64.to_ne_bytes());
        }
    }
}

impl accesskit::ActivationHandler for Handler {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.want(Wanted::Everything);
        None
    }
}

impl accesskit::ActionHandler for Handler {
    fn do_action(&mut self, request: ActionRequest) {
        if let Some(wanted) = Wanted::from(request) {
            self.want(wanted);
        }
    }
}

impl accesskit::DeactivationHandler for Handler {
    fn deactivate_accessibility(&mut self) {
        self.want(Wanted::Nothing);
    }
}

pub(crate) struct Bridge {
    adapter: Adapter,
    wanted: Receiver<Wanted>,
    wake: Arc<OwnedFd>,
    pub(crate) title: String,
    previous: HashMap<NodeId, accesskit::Node>,
    focused: bool,
}

impl Bridge {
    pub(crate) fn new(title: String) -> io::Result<Self> {
        let (sender, wanted) = channel();
        let wake = Arc::new(eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?);
        let handler = Handler {
            wanted: sender,
            wake: wake.clone(),
        };
        let adapter = Adapter::new(handler.clone(), handler.clone(), handler);
        Ok(Self {
            adapter,
            wanted,
            wake,
            title,
            previous: HashMap::new(),
            focused: false,
        })
    }

    pub(crate) fn requests(&self) -> BorrowedFd<'_> {
        self.wake.as_fd()
    }

    pub(crate) fn dispatch(
        &mut self,
        scene: &Scene,
        window: &Window,
        events: &mut Vec<Event>,
    ) -> io::Result<()> {
        rustix::io::read(&self.wake, &mut [0u8; 8])?;
        while let Ok(wanted) = self.wanted.try_recv() {
            let node = match &wanted {
                Wanted::Everything => {
                    self.previous.clear();
                    self.update(scene, window);
                    continue;
                }
                Wanted::Nothing => {
                    self.previous.clear();
                    continue;
                }
                Wanted::Click(node)
                | Wanted::Focus(node)
                | Wanted::Select(node, _)
                | Wanted::Replace(node, _) => node,
            };
            let tree = scene.accessible_tree(&self.title, window.logical_size(SurfaceId::MAIN));
            let Some(&node) = tree.actions.get(node) else {
                continue;
            };
            events.push(match wanted {
                Wanted::Focus(_) => Event::Focus(node),
                Wanted::Select(_, places) => Event::SelectText(node, places),
                Wanted::Replace(_, text) => Event::ReplaceText(node, text.into()),
                _ if scene.clickable_at_center(node) => Event::Pointer(PointerEvent::Click(node)),
                _ => continue,
            });
        }
        Ok(())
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
