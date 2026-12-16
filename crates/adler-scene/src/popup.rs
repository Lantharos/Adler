use taffy::NodeId;

use crate::scene::Root;
use crate::{Node, Scene};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    Top,
    #[default]
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    Start,
    #[default]
    Center,
    End,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PopupPlacement {
    pub side: Side,
    pub align: Align,
    pub gap: f32,
    pub shift: f32,
    pub from_center: bool,
    pub grab: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Anchored {
    anchor: NodeId,
    placement: PopupPlacement,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Popup {
    pub root: Node,
    pub anchor: Node,
    pub placement: PopupPlacement,
}

impl Scene {
    pub fn add_popup(&mut self, node: Node, anchor: Node, placement: PopupPlacement) {
        self.roots.insert(
            node.0,
            Root::new(Some(Anchored {
                anchor: anchor.0,
                placement,
            })),
        );
    }

    pub fn add_decoration(&mut self, node: Node, toplevel: u32) {
        let mut root = Root::new(None);
        root.decorates = Some(toplevel);
        self.roots.insert(node.0, root);
    }

    pub fn decorations(&self) -> impl Iterator<Item = (Node, u32)> + '_ {
        self.roots
            .iter()
            .filter_map(|(&root, surface)| Some((Node(root), surface.decorates?)))
    }

    pub fn add_sheet(&mut self, node: Node, toplevel: u32, top: u32) {
        self.roots
            .entry(node.0)
            .or_insert_with(|| Root::new(None))
            .sheet = Some((toplevel, top));
    }

    pub fn holds_sheet(&self, node: Node) -> bool {
        self.roots
            .get(&node.0)
            .is_some_and(|root| root.sheet.is_some())
    }

    pub fn sheets(&self) -> impl Iterator<Item = (Node, (u32, u32))> + '_ {
        self.roots
            .iter()
            .filter_map(|(&root, surface)| Some((Node(root), surface.sheet?)))
    }

    pub fn add_cover(&mut self, node: Node, output: u32) {
        let mut root = Root::new(None);
        root.covers = Some(output);
        self.roots.insert(node.0, root);
    }

    pub fn covers(&self) -> impl Iterator<Item = (Node, u32)> + '_ {
        self.roots
            .iter()
            .filter_map(|(&root, surface)| Some((Node(root), surface.covers?)))
    }

    pub fn popups(&self) -> impl Iterator<Item = Popup> + '_ {
        self.roots.iter().filter_map(|(&root, surface)| {
            let anchored = surface.anchored?;
            Some(Popup {
                root: Node(root),
                anchor: Node(anchored.anchor),
                placement: anchored.placement,
            })
        })
    }

    pub(crate) fn anchored_to(&self, anchor: NodeId) -> Vec<NodeId> {
        self.roots
            .iter()
            .filter(|(_, surface)| {
                surface
                    .anchored
                    .is_some_and(|anchored| anchored.anchor == anchor)
            })
            .map(|(&root, _)| root)
            .collect()
    }
}
