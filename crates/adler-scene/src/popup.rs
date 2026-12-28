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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FluidTarget {
    Open,
    Closed,
    Track(f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PopupPlacement {
    pub side: Side,
    pub align: Align,
    pub gap: f32,
    pub overlap: f32,
    pub margin: u32,
    pub shift: f32,
    pub from_center: bool,
    pub grab: bool,
    pub parent_press: bool,
    pub sheet: bool,
    /// Over the middle of its anchor rather than beside it.
    pub centered: bool,
    pub fluid: Option<FluidTarget>,
}

impl PopupPlacement {
    pub fn point_anchor(self, rect: [f32; 4]) -> bool {
        self.align == Align::Start && rect[2] <= 1.0 && rect[3] <= 1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Popup {
    pub root: Node,
    pub anchor: Node,
    pub placement: PopupPlacement,
}

impl Scene {
    pub fn add_popup(&mut self, node: Node, anchor: Node, placement: PopupPlacement) {
        let mut root = Root::new(Some(anchor.0));
        root.popup = Some(placement);
        self.roots.insert(node.0, root);
    }

    pub fn anchor_popup(&mut self, root: Node, anchor: Node, [x, y, w, h]: [f32; 4]) {
        let parent = self.root_of(anchor);
        let pointer = [self.pointer_at, self.other.pointer_at]
            .into_iter()
            .flatten()
            .find(|&(root, [px, py])| {
                root == parent && (x..=x + w).contains(&px) && (y..=y + h).contains(&py)
            })
            .map(|(_, point)| point);
        let surface = self.roots.get_mut(&root.0).expect("popup is attached");
        surface.fluid.get_or_insert_with(Box::default).pointer = pointer;
    }

    pub(crate) fn hover_popup(&mut self, root: Node, point: [f32; 2]) {
        if let Some(fluid) = self
            .roots
            .get_mut(&root.0)
            .and_then(|surface| surface.fluid.as_mut())
            && let Some(frame) = fluid.shown
            && fluid.open()
        {
            let [x, y, w, h] = frame.rect;
            fluid.hovered = Some([point[0].clamp(x, x + w), point[1].clamp(y, y + h)]);
        }
    }

    pub fn position_popup(&mut self, root: Node, origin: [i32; 2]) {
        if let Some(fluid) = self
            .roots
            .get_mut(&root.0)
            .and_then(|surface| surface.fluid.as_mut())
        {
            fluid.origin = origin.map(|p| p as f32);
        }
    }

    pub fn update_popup(&mut self, node: Node, placement: PopupPlacement) {
        if let Some(surface) = self.roots.get_mut(&node.0) {
            surface.popup = Some(placement);
            self.touch(node.0);
        }
    }

    pub fn set_surface_owner(&mut self, node: Node, owner: Node) {
        self.roots
            .get_mut(&node.0)
            .expect("surface is attached")
            .owner = Some(owner.0);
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
            Some(Popup {
                root: Node(root),
                anchor: Node(surface.owner?),
                placement: surface.popup?,
            })
        })
    }

    pub(crate) fn owned_by(&self, owner: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.roots
            .iter()
            .filter_map(move |(&root, surface)| (surface.owner == Some(owner)).then_some(root))
    }
}
