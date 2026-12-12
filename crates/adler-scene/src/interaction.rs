use taffy::NodeId;

use crate::{Node, Scene, Visual};

impl Scene {
    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        let target = self.hit(self.root, (0.0, 0.0), (x, y));
        self.set_hovered(target);
    }

    pub fn pointer_left(&mut self) {
        self.set_hovered(None);
    }

    pub fn pointer_button(&mut self, pressed: bool) -> Option<Node> {
        if pressed {
            self.pressed = self.hovered;
            self.restyle(self.pressed);
            return None;
        }
        let released = self.pressed.take();
        self.restyle(released);
        released.filter(|&id| Some(id) == self.hovered).map(Node)
    }

    pub fn set_states(&mut self, node: Node, hover: Option<Visual>, pressed: Option<Visual>) {
        let data = self
            .tree
            .get_node_context_mut(node.0)
            .expect("every node carries its data");
        if data.states.hover != hover || data.states.pressed != pressed {
            data.states.hover = hover;
            data.states.pressed = pressed;
            self.mark_changed();
        }
    }

    pub fn set_listening(&mut self, node: Node, listening: bool) {
        self.data_mut(node).states.listening = listening;
    }

    pub(crate) fn effective_visual(&self, id: NodeId) -> Visual {
        let data = self
            .tree
            .get_node_context(id)
            .expect("every node carries its data");
        let hovered = self.hovered == Some(id);
        let pressed = hovered && self.pressed == Some(id);
        let state = if pressed {
            data.states.pressed.or(data.states.hover)
        } else {
            None
        };
        state
            .or(if hovered { data.states.hover } else { None })
            .unwrap_or(data.visual)
    }

    fn set_hovered(&mut self, target: Option<NodeId>) {
        if self.hovered != target {
            let previous = std::mem::replace(&mut self.hovered, target);
            self.restyle(previous);
            self.restyle(target);
        }
    }

    fn restyle(&mut self, id: Option<NodeId>) {
        let styled = id
            .and_then(|id| self.tree.get_node_context(id))
            .is_some_and(|data| data.states.hover.is_some() || data.states.pressed.is_some());
        if styled {
            self.mark_changed();
        }
    }

    pub fn rect(&self, node: Node) -> Option<[f32; 4]> {
        let size = self.tree.layout(node.0).ok()?.size;
        let mut x = 0.0;
        let mut y = 0.0;
        let mut current = Some(node.0);
        while let Some(id) = current {
            let location = self.tree.layout(id).ok()?.location;
            x += location.x;
            y += location.y;
            current = self.tree.parent(id);
        }
        Some([x, y, size.width, size.height])
    }

    fn hit(&self, id: NodeId, origin: (f32, f32), point: (f32, f32)) -> Option<NodeId> {
        let layout = self.tree.layout(id).ok()?;
        let x = origin.0 + layout.location.x;
        let y = origin.1 + layout.location.y;
        let inside = point.0 >= x
            && point.1 >= y
            && point.0 < x + layout.size.width
            && point.1 < y + layout.size.height;
        if !inside {
            return None;
        }
        let children = self.tree.children(id).ok()?;
        children
            .iter()
            .rev()
            .find_map(|&child| self.hit(child, (x, y), point))
            .or_else(|| {
                let data = self.tree.get_node_context(id)?;
                data.states.hit_testable().then_some(id)
            })
    }
}
