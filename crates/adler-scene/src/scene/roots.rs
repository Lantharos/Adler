use taffy::NodeId;

use crate::input::Tap;
use crate::motion::{Fluid, Motions, Resize};
use crate::paint::DamageTracker;
use crate::{GlassMaterial, LayerPlacement, Node, PopupPlacement, Scene};

/// A tree of nodes with a surface of its own.
#[derive(Default)]
pub(crate) struct Root {
    pub(crate) owner: Option<NodeId>,
    pub(crate) popup: Option<PopupPlacement>,
    pub(crate) decorates: Option<u32>,
    pub(crate) sheet: Option<(u32, u32)>,
    pub(crate) covers: Option<u32>,
    pub(crate) layer: Option<(u32, LayerPlacement)>,
    pub(crate) tap: Option<Tap>,
    pub(crate) visible: foldhash::HashSet<NodeId>,
    pub(crate) damage: DamageTracker,
    pub(crate) motions: Motions,
    pub(crate) frame: Option<Resize>,
    pub(crate) fluid: Option<Box<Fluid>>,
    pub(crate) size: Option<(f32, f32)>,
    pub(crate) needs_layout: bool,
    pub(crate) changed: bool,
    pub(crate) glass_material: GlassMaterial,
}

impl Root {
    pub(crate) fn new(owner: Option<NodeId>) -> Self {
        Self {
            owner,
            needs_layout: true,
            changed: true,
            ..Self::default()
        }
    }
}

impl Scene {
    pub(crate) fn surface(&self, root: Node) -> &Root {
        self.roots
            .get(&root.0)
            .expect("the node is a root of this scene")
    }

    pub(crate) fn surface_mut(&mut self, root: Node) -> &mut Root {
        self.roots
            .get_mut(&root.0)
            .expect("the node is a root of this scene")
    }

    pub fn is_root(&self, node: Node) -> bool {
        self.roots.contains_key(&node.0)
    }

    pub fn root_of(&self, node: Node) -> Node {
        Node(self.top(node.0))
    }

    pub(crate) fn top(&self, id: NodeId) -> NodeId {
        std::iter::successors(Some(id), |&id| self.tree.parent(id))
            .last()
            .expect("the chain starts with the node itself")
    }

    pub(crate) fn touch(&mut self, id: NodeId) {
        let top = self.top(id);
        if let Some(root) = self.roots.get_mut(&top) {
            root.changed = true;
        }
    }

    pub(crate) fn touch_layout(&mut self, id: NodeId) {
        let top = self.top(id);
        if let Some(root) = self.roots.get_mut(&top) {
            root.needs_layout = true;
        }
    }

    pub fn take_changed(&mut self, root: Node) -> bool {
        let root = self.surface_mut(root);
        std::mem::take(&mut root.changed) | root.needs_layout
    }

    pub fn set_glass_material(&mut self, root: Node, material: GlassMaterial) {
        let surface = self.surface_mut(root);
        if surface.glass_material != material {
            surface.glass_material = material;
            surface.changed = true;
        }
    }
}
