use taffy::{NodeId, TraversePartialTree};

use crate::motion::{Affine, Motions, Phase};
use crate::paint::{clips, pose_of};
use crate::{Listen, Motion, Node, Scene, Variants, Visual};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Group {
    hovered: bool,
    pressed: bool,
}

pub(crate) struct Pointed {
    pub(crate) tap: Option<NodeId>,
    hovered: Vec<NodeId>,
    pressed: Vec<NodeId>,
}

impl Pointed {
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
    pub fn set_states(&mut self, node: Node, variants: Variants) {
        let data = self.data_mut(node);
        if data.states.variants != variants {
            data.states.variants = variants;
            self.touch(node.0);
        }
    }

    pub fn set_motion(&mut self, node: Node, motion: Motion) {
        let data = self.data_mut(node);
        if data.motion == motion {
            return;
        }
        let replay = data.motion.transition_key != motion.transition_key;
        data.motion = motion;
        if replay && let Some(from) = data.states.variants.starting {
            let root = self.top(node.0);
            if let Some(surface) = self.roots.get_mut(&root) {
                surface.motions.restart(node.0, pose_of(&from, 1.0));
            }
        }
        self.touch(node.0);
    }

    pub fn listen(&mut self, node: Node, listen: Listen) {
        self.data_mut(node).states.listens.add(listen);
        if listen == Listen::Visibility {
            self.visibility.entry(node.0).or_default();
        }
        if listen == Listen::Layout && !self.layout_listeners.contains(&node.0) {
            self.layout_listeners.push(node.0);
        }
        if listen == Listen::Place && !self.placed.contains(&node.0) {
            self.placed.push(node.0);
        }
    }

    pub(crate) fn pointed(&self, tap: Option<NodeId>) -> Pointed {
        let pressed = self
            .pointer
            .pressed
            .filter(|_| self.pointer.pressed == self.pointer.hovered);
        let mut hovered = self.lineage(self.pointer.hovered);
        let mut pressed = self.lineage(pressed.or(tap));
        if self.other.hovered.is_some() {
            hovered.extend(self.lineage(self.other.hovered));
            if self.other.pressed == self.other.hovered {
                pressed.extend(self.lineage(self.other.pressed));
            }
        }
        Pointed {
            tap,
            hovered,
            pressed,
        }
    }

    pub(crate) fn effective_visual(
        &self,
        id: NodeId,
        group: Group,
        tap: Option<NodeId>,
    ) -> (Visual, Phase) {
        let data = self
            .tree
            .get_node_context(id)
            .expect("every node carries its data");
        let variants = &data.states.variants;
        let hovered = self.pointer.hovered == Some(id) || self.other.hovered == Some(id);
        let pressed = tap == Some(id)
            || (self.pointer.hovered == Some(id) && self.pointer.pressed == Some(id))
            || (self.other.hovered == Some(id) && self.other.pressed == Some(id));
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

    pub(crate) fn lineage(&self, id: Option<NodeId>) -> Vec<NodeId> {
        std::iter::successors(id, |&id| self.tree.parent(id)).collect()
    }

    pub(crate) fn restyle(&mut self, id: Option<NodeId>) {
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

    /// Where a node comes to rest on its surface, moved and scrolled as its style says.
    pub fn rect(&self, node: Node) -> Option<[f32; 4]> {
        let size = self.tree.layout(node.0).ok()?.size;
        let [mut x, mut y] = [0.0; 2];
        for id in std::iter::successors(Some(node.0), |&id| self.tree.parent(id)) {
            let location = self.tree.layout(id).ok()?.location;
            let moved = self.tree.get_node_context(id)?.visual.transform;
            x += location.x + moved.x;
            y += location.y + moved.y;
        }
        Some([x, y, size.width, size.height])
    }

    pub fn places(&self, root: Node) -> Vec<(Node, [f32; 4])> {
        self.placed
            .iter()
            .filter(|&&id| self.top(id) == root.0)
            .filter_map(|&id| Some((Node(id), self.visible_rect(Node(id))?)))
            .collect()
    }

    /// Where a node comes to rest, unless it or something it is in is transparent.
    pub fn visible_rect(&self, node: Node) -> Option<[f32; 4]> {
        std::iter::successors(Some(node.0), |&id| self.tree.parent(id))
            .all(|id| {
                self.tree
                    .get_node_context(id)
                    .is_some_and(|data| data.visual.opacity > 0.0)
            })
            .then(|| self.rect(node))?
    }

    /// How a node is moved on screen right now, and where it is before that.
    fn shown_in(
        &self,
        motions: &Motions,
        id: NodeId,
        parent: Affine,
        origin: (f32, f32),
    ) -> Option<(Affine, (f32, f32))> {
        let layout = self.tree.layout(id).ok()?;
        let x = origin.0 + layout.location.x;
        let y = origin.1 + layout.location.y;
        let data = self.tree.get_node_context(id)?;
        let pose = motions.shown(id, &data.motion);
        let [origin_x, origin_y] = data.motion.origin;
        let pivot = (
            x + layout.size.width * origin_x,
            y + layout.size.height * origin_y,
        );
        Some((parent.then(Affine::around(pivot, pose)), (x, y)))
    }

    /// A point on a surface, measured from the top left of a node as it is on screen right now.
    pub(crate) fn point_in(&self, id: NodeId, root: Node, point: [f32; 2]) -> Option<[f32; 2]> {
        let motions = &self.roots.get(&root.0)?.motions;
        let start = (Affine::IDENTITY, (0.0, 0.0));
        let (affine, (left, top)) = self
            .lineage(Some(id))
            .into_iter()
            .rev()
            .try_fold(start, |(affine, origin), id| {
                self.shown_in(motions, id, affine, origin)
            })?;
        let (x, y) = affine.unapply(self.content_point(root, point).into());
        Some([x - left, y - top])
    }

    pub(crate) fn hit(
        &self,
        motions: &Motions,
        id: NodeId,
        parent: Affine,
        origin: (f32, f32),
        point: (f32, f32),
    ) -> Option<NodeId> {
        let (affine, (x, y)) = self.shown_in(motions, id, parent, origin)?;
        let size = self.tree.layout(id).ok()?.size;
        let data = self.tree.get_node_context(id)?;
        let (local_x, local_y) = affine.unapply(point);
        let inside =
            local_x >= x && local_y >= y && local_x < x + size.width && local_y < y + size.height;
        if !inside && !data.spills {
            return None;
        }
        (0..self.tree.child_count(id))
            .rev()
            .find_map(|index| {
                let child = self.tree.get_child_id(id, index);
                self.hit(motions, child, affine, (x, y), point)
            })
            .or_else(|| (inside && (data.states.hit_testable() || self.inks_at(id))).then_some(id))
    }

    pub(crate) fn mark_spills(&mut self, id: NodeId) -> bool {
        let children = self.tree.child_count(id);
        if children == 0 {
            return false;
        }
        let size = self.tree.layout(id).expect("node is laid out").size;
        let mut spills = false;
        for index in 0..children {
            let child = self.tree.get_child_id(id, index);
            let layout = self.tree.layout(child).expect("node is laid out");
            let (at, room) = (layout.location, layout.size);
            spills |= at.x < 0.0
                || at.y < 0.0
                || at.x + room.width > size.width
                || at.y + room.height > size.height;
            spills |= self.mark_spills(child);
        }
        spills &= !clips(self, id);
        self.tree
            .get_node_context_mut(id)
            .expect("every node carries its data")
            .spills = spills;
        spills
    }
}
