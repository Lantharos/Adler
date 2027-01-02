use taffy::NodeId;

use crate::{Listen, Node, PointerEvent, Scene};

/// Files that are dragged over nodes.
impl Scene {
    pub fn files_moved(&mut self, root: Node, x: f32, y: f32) -> Vec<PointerEvent> {
        self.pointer.files_at = Some((root, [x, y]));
        self.refresh_file_target()
    }

    pub fn refresh_file_target(&mut self) -> Vec<PointerEvent> {
        let under = self
            .pointer
            .files_at
            .and_then(|(root, at)| self.hit_at(root, at));
        self.set_file_target(self.listener_above(under, Listen::Files))
    }

    pub fn files_left(&mut self) -> Vec<PointerEvent> {
        self.pointer.files_at = None;
        self.set_file_target(None)
    }

    pub fn files_root(&self) -> Option<Node> {
        self.pointer.files_at.map(|(root, _)| root)
    }

    pub fn takes_files(&self) -> bool {
        self.pointer.file_target.is_some()
    }

    pub fn files_dropped(&mut self) -> Option<(Node, [f32; 2])> {
        let (root, at) = self.pointer.files_at.take()?;
        let node = Node(self.pointer.file_target.take()?);
        Some((node, self.point_in(node.0, root, at)?))
    }

    fn set_file_target(&mut self, target: Option<NodeId>) -> Vec<PointerEvent> {
        let previous = std::mem::replace(&mut self.pointer.file_target, target);
        if previous == target {
            return Vec::new();
        }
        let left = previous.map(|id| PointerEvent::FileHover(Node(id), false));
        let entered = target.map(|id| PointerEvent::FileHover(Node(id), true));
        left.into_iter().chain(entered).collect()
    }
}
