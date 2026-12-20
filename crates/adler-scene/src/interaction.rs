use taffy::{NodeId, TraversePartialTree};

use crate::motion::{Affine, Motions, Phase};
use crate::{Listen, Motion, Node, Scene, Variants, Visual};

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

    pub fn listen(&mut self, node: Node, listen: Listen) {
        self.data_mut(node).states.listens.add(listen);
        if listen == Listen::Layout && !self.layout_listeners.contains(&node.0) {
            self.layout_listeners.push(node.0);
        }
    }

    pub(crate) fn pointer(&self) -> Pointer {
        let pressed = self.pressed.filter(|_| self.pressed == self.hovered);
        let mut hovered = self.lineage(self.hovered);
        let mut pressed = self.lineage(pressed);
        if self.other.hovered.is_some() {
            hovered.extend(self.lineage(self.other.hovered));
            if self.other.pressed == self.other.hovered {
                pressed.extend(self.lineage(self.other.pressed));
            }
        }
        Pointer { hovered, pressed }
    }

    pub(crate) fn effective_visual(&self, id: NodeId, group: Group) -> (Visual, Phase) {
        let data = self
            .tree
            .get_node_context(id)
            .expect("every node carries its data");
        let variants = &data.states.variants;
        let hovered = self.hovered == Some(id) || self.other.hovered == Some(id);
        let pressed = (self.hovered == Some(id) && self.pressed == Some(id))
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

    pub(crate) fn hit(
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
        (0..self.tree.child_count(id))
            .rev()
            .find_map(|index| {
                let child = self.tree.get_child_id(id, index);
                self.hit(motions, child, affine, (x, y), point)
            })
            .or_else(|| {
                let data = self.tree.get_node_context(id)?;
                (data.states.hit_testable() || self.inks_at(id)).then_some(id)
            })
    }
}

impl Scene {
    pub fn inspect(&self, mut visit: impl FnMut(u64, Option<u64>, &str, [f32; 4], bool)) {
        use taffy::TraversePartialTree;
        let mut pending = vec![(self.root, None)];
        while let Some((id, mut parent)) = pending.pop() {
            let Some(data) = self.tree.get_node_context(id) else {
                continue;
            };
            let text = data.text.as_ref().map_or("", |t| t.content.as_str());
            let click = data.states.listens.has(crate::Listen::Click);
            if (click || !text.is_empty())
                && let Some(bounds @ [x, y, w, h]) = self.rect(Node(id))
                && w > 0.
                && h > 0.
            {
                let mut hit = if click {
                    self.hit_at(self.root(), [x + w * 0.5, y + h * 0.5])
                } else {
                    None
                };
                while let Some(child) = hit
                    && child != id
                {
                    if self
                        .tree
                        .get_node_context(child)
                        .is_some_and(|n| n.states.listens.has(crate::Listen::Click))
                    {
                        break;
                    }
                    hit = self.tree.parent(child);
                }
                visit(id.into(), parent, text, bounds, hit == Some(id));
                parent = Some(id.into());
            }
            pending.extend(self.tree.child_ids(id).map(|child| (child, parent)));
        }
    }
}
