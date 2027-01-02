mod accessibility;
mod layer;
mod layout;
mod popup;
mod reading;
mod roots;
mod structure;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use adler_text::{TextLayout, TextSpan};
use taffy::{NodeId, Style, TaffyTree};

use crate::drawing::{Drawing, Read};
use crate::element::States;
use crate::graph::GraphView;
use crate::grid::{Grid, GridFit, GridView};
use crate::ink::{Ink, Inked};
use crate::input::{PointerState, Selecting};
use crate::pictures::Shown;
use crate::screen::{Screen, ScreenView};
use crate::{Color, Motion, Picture, Typography, Visual};
pub use accessibility::{Accessibility, AccessibleTree};
pub use layer::{LayerKeyboard, LayerPlacement, Level};
pub use popup::{Align, FluidTarget, Popup, PopupPlacement, Side};
pub use reading::read_place;
pub(crate) use roots::Root;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Node(pub(crate) NodeId);

pub(crate) struct Text {
    pub(crate) content: String,
    pub(crate) spans: Vec<TextSpan>,
    pub(crate) colors: Vec<Option<Color>>,
    pub(crate) layout: Option<TextLayout>,
    pub(crate) offset: [f32; 2],
}

#[derive(Default)]
pub(crate) struct NodeData {
    pub(crate) accessibility: Option<Box<Accessibility>>,
    pub(crate) visual: Visual,
    pub(crate) states: States,
    pub(crate) typography: Typography,
    pub(crate) text: Option<Text>,
    pub(crate) image: Option<Picture>,
    pub(crate) motion: Motion,
    pub(crate) preview: Option<u32>,
    pub(crate) ink: Option<Box<Ink>>,
    pub(crate) grid: Option<GridView>,
    pub(crate) screen: Option<ScreenView>,
    pub(crate) graph: Option<Box<GraphView>>,
    pub(crate) spills: bool,
}

pub struct Scene {
    pub(crate) pointer: PointerState,
    pub(crate) other: PointerState,
    pub(crate) tree: TaffyTree<NodeData>,
    pub(crate) root: NodeId,
    pub(crate) roots: HashMap<NodeId, Root>,
    pub(crate) text_nodes: Vec<NodeId>,
    pub(crate) shown_pictures: foldhash::HashMap<NodeId, Shown>,
    pub(crate) layout_listeners: Vec<NodeId>,
    pub(crate) visibility: HashMap<NodeId, Option<bool>>,
    pub(crate) placed: Vec<NodeId>,
    pub(crate) reported: HashMap<NodeId, [f32; 2]>,
    pub(crate) ink_nodes: Vec<NodeId>,
    pub(crate) grid_nodes: Vec<NodeId>,
    pub(crate) grids: HashMap<u32, Grid>,
    /// What is written in the field that has the keyboard, and the node its caret is in.
    field: Option<(Node, Read)>,
    pub(crate) drawings: HashMap<NodeId, Rc<RefCell<dyn Drawing>>>,
    pub(crate) grid_fits: HashMap<NodeId, GridFit>,
    pub(crate) new_grid_fits: Vec<(Node, GridFit)>,
    pub(crate) screen_nodes: Vec<NodeId>,
    pub(crate) screens: HashMap<u32, Screen>,
    pub(crate) drawn_screens: Vec<u32>,
    pub(crate) inked: Vec<(Node, Inked)>,
    pub(crate) focus: Option<NodeId>,
    pub(crate) ring: Option<(NodeId, Color)>,
    pub(crate) selecting: Selecting,
    pub(crate) hovered_span: Option<(NodeId, u32)>,
    pub(crate) touching: bool,
    pub(crate) still: bool,
    pub(crate) reduced: bool,
    square: bool,
    blurs: bool,
}

impl Scene {
    pub fn new(layout: Style, visual: Visual) -> Self {
        let mut tree = TaffyTree::new();
        let root = tree
            .new_leaf_with_context(
                layout,
                NodeData {
                    visual,
                    ..NodeData::default()
                },
            )
            .expect("a fresh tree accepts its root");
        Self {
            tree,
            root,
            roots: HashMap::from([(root, Root::new(None))]),
            text_nodes: Vec::new(),
            shown_pictures: Default::default(),
            pointer: PointerState::default(),
            other: PointerState::default(),
            layout_listeners: Vec::new(),
            visibility: HashMap::new(),
            placed: Vec::new(),
            reported: HashMap::new(),
            ink_nodes: Vec::new(),
            grid_nodes: Vec::new(),
            grids: HashMap::new(),
            field: None,
            drawings: HashMap::new(),
            grid_fits: HashMap::new(),
            new_grid_fits: Vec::new(),
            screen_nodes: Vec::new(),
            screens: HashMap::new(),
            drawn_screens: Vec::new(),
            inked: Vec::new(),
            focus: None,
            ring: None,
            selecting: Default::default(),
            hovered_span: None,
            touching: false,
            still: false,
            reduced: false,
            square: false,
            blurs: true,
        }
    }

    pub fn root(&self) -> Node {
        Node(self.root)
    }

    pub fn set_still(&mut self, still: bool) {
        self.still = still;
    }

    pub fn set_reduced(&mut self, reduced: bool) {
        self.reduced = reduced;
    }

    pub fn set_square(&mut self, square: bool) {
        if self.square != square {
            self.square = square;
            self.repaint();
        }
    }

    /// Whether the compositor blurs what is behind glass. Where it doesn't, glass is solid.
    pub fn set_blurs(&mut self, blurs: bool) {
        if self.blurs != blurs {
            self.blurs = blurs;
            self.repaint();
        }
    }

    fn repaint(&mut self) {
        for surface in self.roots.values_mut() {
            surface.changed = true;
        }
    }

    pub(crate) fn backed(&self, visual: &Visual) -> Color {
        let see_through = self.blurs || !visual.glass || visual.glass_shade.is_some();
        if see_through || visual.background.a == 0.0 {
            visual.background
        } else {
            visual.background.with_alpha(1.0)
        }
    }

    pub(crate) fn rounded(&self, visual: &Visual, radius: f32) -> f32 {
        if self.square && !visual.round {
            0.0
        } else {
            radius
        }
    }

    pub(crate) fn data_mut(&mut self, node: Node) -> &mut NodeData {
        self.tree
            .get_node_context_mut(node.0)
            .expect("every node carries its data")
    }
}
