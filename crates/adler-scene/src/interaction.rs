use taffy::NodeId;

use crate::motion::{Affine, Motions, Phase};
use crate::{Motion, Node, Scene, Variants, Visual};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Group {
    hovered: bool,
    pressed: bool,
}

pub(crate) struct Pointer {
    hovered: Vec<NodeId>,
    pressed: Vec<NodeId>,
}

impl Pointer {
    pub(crate) fn group(&self, id: NodeId, inherited: Group) -> Group {
        Group {
            hovered: self.hovered.contains(&id),
            pressed: self.pressed.contains(&id),
        }
        .or(inherited)
    }
}

impl Group {
    fn or(self, inherited: Self) -> Self {
        if self.hovered || self.pressed {
            self
        } else {
            inherited
        }
    }
}

impl Scene {
    pub fn pointer_moved(&mut self, root: Node, x: f32, y: f32) {
        let motions = &self.roots[&root.0].motions;
        let target = self.hit(motions, root.0, Affine::IDENTITY, (0.0, 0.0), (x, y));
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

    pub fn pointer_on_listener(&self) -> bool {
        self.lineage(self.hovered).into_iter().any(|id| {
            self.tree
                .get_node_context(id)
                .is_some_and(|data| data.states.listening)
        })
    }

    pub fn set_states(&mut self, node: Node, variants: Variants) {
        let data = self.data_mut(node);
        if data.states.variants != variants {
            data.states.variants = variants;
            self.touch(node.0);
        }
    }

    pub fn set_motion(&mut self, node: Node, motion: Motion) {
        let data = self.data_mut(node);
        if data.motion != motion {
            data.motion = motion;
            self.touch(node.0);
        }
    }

    pub fn set_listening(&mut self, node: Node, listening: bool) {
        self.data_mut(node).states.listening = listening;
    }

    pub(crate) fn pointer(&self) -> Pointer {
        let pressed = self.pressed.filter(|_| self.pressed == self.hovered);
        Pointer {
            hovered: self.lineage(self.hovered),
            pressed: self.lineage(pressed),
        }
    }

    pub(crate) fn effective_visual(&self, id: NodeId, group: Group) -> (Visual, Phase) {
        let data = self
            .tree
            .get_node_context(id)
            .expect("every node carries its data");
        let variants = &data.states.variants;
        let hovered = self.hovered == Some(id);
        let pressed = hovered && self.pressed == Some(id);
        let own = if pressed {
            variants.pressed.or(variants.hover)
        } else if hovered {
            variants.hover
        } else {
            None
        };
        let grouped = if group.pressed {
            variants.group_pressed.or(variants.group_hover)
        } else if group.hovered {
            variants.group_hover
        } else {
            None
        };
        let phase = if pressed || group.pressed {
            Phase::Pressed
        } else if hovered || group.hovered {
            Phase::Hover
        } else {
            Phase::Rest
        };
        (own.or(grouped).unwrap_or(data.visual), phase)
    }

    fn lineage(&self, id: Option<NodeId>) -> Vec<NodeId> {
        std::iter::successors(id, |&id| self.tree.parent(id)).collect()
    }

    fn set_hovered(&mut self, target: Option<NodeId>) {
        if self.hovered != target {
            let previous = std::mem::replace(&mut self.hovered, target);
            self.restyle(previous);
            self.restyle(target);
        }
    }

    fn restyle(&mut self, id: Option<NodeId>) {
        let lineage = self.lineage(id);
        let styled = lineage.iter().any(|&id| {
            self.tree
                .get_node_context(id)
                .is_some_and(|data| data.states.variants.styled() || data.states.variants.group)
        });
        if let (true, Some(&top)) = (styled, lineage.last()) {
            self.touch(top);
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

    fn local_affine(
        &self,
        motions: &Motions,
        id: NodeId,
        [x, y, width, height]: [f32; 4],
    ) -> Affine {
        let data = self
            .tree
            .get_node_context(id)
            .expect("every node carries its data");
        let pose = motions.shown(id, data.motion.layout_id.as_deref());
        let [origin_x, origin_y] = data.motion.origin;
        Affine::around((x + width * origin_x, y + height * origin_y), pose)
    }

    fn hit(
        &self,
        motions: &Motions,
        id: NodeId,
        parent: Affine,
        origin: (f32, f32),
        point: (f32, f32),
    ) -> Option<NodeId> {
        let layout = self.tree.layout(id).ok()?;
        let x = origin.0 + layout.location.x;
        let y = origin.1 + layout.location.y;
        let rect = [x, y, layout.size.width, layout.size.height];
        let affine = parent.then(self.local_affine(motions, id, rect));
        let (local_x, local_y) = affine.unapply(point);
        let inside = local_x >= x
            && local_y >= y
            && local_x < x + layout.size.width
            && local_y < y + layout.size.height;
        if !inside {
            return None;
        }
        let children = self.tree.children(id).ok()?;
        children
            .iter()
            .rev()
            .find_map(|&child| self.hit(motions, child, affine, (x, y), point))
            .or_else(|| {
                let data = self.tree.get_node_context(id)?;
                data.states.hit_testable().then_some(id)
            })
    }
}
