use taffy::{Display, NodeId, TraversePartialTree};

use crate::paint::{Drawn, Painter, grown, pixels};
use crate::{Color, Listen, Node, Quad, Scene, Visual};

const RING_WIDTH: f32 = 2.0;
const RING_GAP: f32 = 2.0;

impl Scene {
    pub fn set_focus(&mut self, node: Option<Node>, ring: Option<(Node, Color)>) {
        let ring = ring.map(|(node, color)| (node.0, color));
        let focus = node.map(|node| node.0);
        if self.focus == focus && self.ring == ring {
            return;
        }
        let before = [self.focus, self.ring.map(|(id, _)| id)];
        self.focus = focus;
        self.ring = ring;
        for id in before
            .into_iter()
            .chain([focus, ring.map(|(id, _)| id)])
            .flatten()
        {
            self.touch(id);
        }
    }

    pub fn places_in_order(&self, root: Node) -> Vec<(Node, [f32; 4])> {
        let mut places = Vec::new();
        self.collect_places(root.0, root.0, &mut places);
        places
    }

    fn collect_places(&self, id: NodeId, root: NodeId, places: &mut Vec<(Node, [f32; 4])>) {
        if self
            .tree
            .style(id)
            .is_ok_and(|style| style.display == Display::None)
        {
            return;
        }
        let placed = self
            .tree
            .get_node_context(id)
            .is_some_and(|data| data.states.listens.has(Listen::Place));
        if placed
            && let Some(rect) = self.settled_rect(id, root)
            && rect[2] > 0.0
            && rect[3] > 0.0
        {
            places.push((Node(id), rect));
        }
        for child in self.tree.child_ids(id) {
            self.collect_places(child, root, places);
        }
    }
}

impl Painter<'_> {
    pub(crate) fn ring(&mut self, rect: [f32; 4], visual: &Visual, color: Color, drawn: &Drawn) {
        let reach = RING_GAP + RING_WIDTH;
        let scale = self.scale;
        let (rect, [cos, sin]) = drawn
            .affine
            .fold(pixels(grown(rect, reach, (0.0, 0.0)), scale));
        let magnify = scale * drawn.affine.scale();
        self.list.push_quad(Quad {
            rect,
            color: [0.0; 4],
            border_color: drawn.fade(color),
            shape: [
                self.scene.rounded(visual, visual.radius + reach) * magnify,
                RING_WIDTH * magnify,
                cos,
                sin,
            ],
        });
    }
}
