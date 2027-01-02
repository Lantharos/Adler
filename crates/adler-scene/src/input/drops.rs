use taffy::NodeId;

use crate::{Listen, Node, PointerEvent, Scene};

/// What someone drags, and what of it a node takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dragged {
    Files,
    Text,
}

/// Where something from another window is held over this one, or from this one itself.
pub(crate) struct Over {
    root: Node,
    at: [f32; 2],
    files: bool,
    text: bool,
}

impl Over {
    pub(super) fn root(&self) -> Node {
        self.root
    }
}

/// Files and text that are dragged over nodes.
impl Scene {
    /// Follows files or text, or something that can be either.
    pub fn drop_moved(
        &mut self,
        root: Node,
        at: [f32; 2],
        offered: &[Dragged],
    ) -> Vec<PointerEvent> {
        self.pointer.over = Some(Over {
            root,
            at,
            files: offered.contains(&Dragged::Files),
            text: offered.contains(&Dragged::Text),
        });
        let mut events = self.refresh_drop_target();
        if let Some((id, Dragged::Text)) = self.pointer.drop_target
            && let Some(at) = self.point_in(id, root, at)
        {
            events.push(PointerEvent::TextHover(Node(id), Some(at)));
        }
        events
    }

    pub fn refresh_drop_target(&mut self) -> Vec<PointerEvent> {
        let target = self.pointer.over.as_ref().and_then(|over| {
            let under = self.hit_at(over.root, over.at);
            let taking = |offered, listen, dragged| {
                let taker = self.listener_above(under.filter(|_| offered), listen);
                taker.map(|id| (id, dragged))
            };
            taking(over.text, Listen::Text, Dragged::Text)
                .or_else(|| taking(over.files, Listen::Files, Dragged::Files))
        });
        self.set_drop_target(target)
    }

    pub fn drop_left(&mut self) -> Vec<PointerEvent> {
        self.pointer.over = None;
        self.set_drop_target(None)
    }

    pub fn drop_root(&self) -> Option<Node> {
        self.pointer.over.as_ref().map(Over::root)
    }

    /// What the node under it would take.
    pub fn drop_taken(&self) -> Option<Dragged> {
        self.pointer.drop_target.map(|(_, dragged)| dragged)
    }

    pub fn dropped(&mut self) -> Option<(Node, [f32; 2])> {
        let Over { root, at, .. } = self.pointer.over.take()?;
        let (node, _) = self.pointer.drop_target.take()?;
        Some((Node(node), self.point_in(node, root, at)?))
    }

    fn set_drop_target(&mut self, target: Option<(NodeId, Dragged)>) -> Vec<PointerEvent> {
        let previous = std::mem::replace(&mut self.pointer.drop_target, target);
        if previous == target {
            return Vec::new();
        }
        let left = previous.map(|(id, dragged)| match dragged {
            Dragged::Files => PointerEvent::FileHover(Node(id), false),
            Dragged::Text => PointerEvent::TextHover(Node(id), None),
        });
        let entered = target.and_then(|(id, dragged)| {
            (dragged == Dragged::Files).then_some(PointerEvent::FileHover(Node(id), true))
        });
        left.into_iter().chain(entered).collect()
    }
}
