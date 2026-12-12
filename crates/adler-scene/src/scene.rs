use adler_text::{GlyphAtlas, TextLayout, TextSystem};
use taffy::{AvailableSpace, NodeId, Size, Style, TaffyTree};

use crate::damage::DamageTracker;
use crate::element::States;
use crate::interaction::Group;
use crate::motion::{Affine, Motions};
use crate::paint::{Painter, Placement};
use crate::typography::ResolvedTypography;
use crate::{DisplayList, Fit, Image, Motion, Typography, Visual};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Node(pub(crate) NodeId);

pub(crate) struct Text {
    pub(crate) content: String,
    pub(crate) layout: Option<TextLayout>,
}

pub(crate) struct NodeData {
    pub(crate) visual: Visual,
    pub(crate) states: States,
    pub(crate) typography: Typography,
    pub(crate) text: Option<Text>,
    pub(crate) image: Option<(Image, Fit)>,
    pub(crate) motion: Motion,
}

pub struct Scene {
    pub(crate) tree: TaffyTree<NodeData>,
    pub(crate) root: NodeId,
    pub(crate) text_nodes: Vec<NodeId>,
    pub(crate) hovered: Option<NodeId>,
    pub(crate) pressed: Option<NodeId>,
    damage: DamageTracker,
    pub(crate) motions: Motions,
    pub(crate) glass_tint: bool,
    size: (f32, f32),
    pub(crate) needs_layout: bool,
    changed: bool,
}

impl Scene {
    pub fn new(layout: Style, visual: Visual) -> Self {
        let mut tree = TaffyTree::new();
        let root = tree
            .new_leaf_with_context(
                layout,
                NodeData {
                    visual,
                    states: States::default(),
                    typography: Typography::default(),
                    text: None,
                    image: None,
                    motion: Motion::default(),
                },
            )
            .expect("a fresh tree accepts its root");
        Self {
            tree,
            root,
            text_nodes: Vec::new(),
            hovered: None,
            pressed: None,
            damage: DamageTracker::default(),
            motions: Motions::default(),
            glass_tint: true,
            size: (0.0, 0.0),
            needs_layout: true,
            changed: true,
        }
    }

    pub fn root(&self) -> Node {
        Node(self.root)
    }

    pub fn set_glass_tint(&mut self, tint: bool) {
        if self.glass_tint != tint {
            self.glass_tint = tint;
            self.changed = true;
        }
    }

    pub(crate) fn mark_changed(&mut self) {
        self.changed = true;
    }

    pub fn animating(&self) -> bool {
        self.motions.moving()
    }

    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed) | self.needs_layout
    }

    pub fn compute(&mut self, width: f32, height: f32, text_system: &mut TextSystem) {
        if !self.needs_layout && self.size == (width, height) {
            return;
        }
        self.size = (width, height);
        for index in 0..self.text_nodes.len() {
            let id = self.text_nodes[index];
            let unshaped = self
                .tree
                .get_node_context(id)
                .and_then(|data| data.text.as_ref())
                .is_some_and(|text| text.layout.is_none());
            if unshaped {
                let style = self.resolved_typography(id).style;
                let text = self
                    .data_mut(Node(id))
                    .text
                    .as_mut()
                    .expect("checked above");
                text.layout = Some(text_system.layout(&text.content, style));
            }
        }
        let available = Size {
            width: AvailableSpace::Definite(width),
            height: AvailableSpace::Definite(height),
        };
        self.tree
            .compute_layout_with_measure(self.root, available, |inputs, _, data, style| {
                taffy::compute_leaf_layout(
                    inputs,
                    style,
                    |_, _| 0.0,
                    |known, available| {
                        let Some(layout) =
                            data.and_then(|data| data.text.as_mut()?.layout.as_mut())
                        else {
                            return Size::ZERO;
                        };
                        layout.fit(known.width.or(match available.width {
                            AvailableSpace::Definite(width) => Some(width),
                            AvailableSpace::MinContent => Some(0.0),
                            AvailableSpace::MaxContent => None,
                        }));
                        Size {
                            width: known.width.unwrap_or(layout.width().ceil()),
                            height: known.height.unwrap_or(layout.height().ceil()),
                        }
                    },
                )
            })
            .expect("layout of a valid tree succeeds");
        for &id in &self.text_nodes {
            let content_width = self
                .tree
                .layout(id)
                .expect("text node is laid out")
                .content_box_width();
            if let Some(layout) = self
                .tree
                .get_node_context_mut(id)
                .and_then(|data| data.text.as_mut()?.layout.as_mut())
            {
                layout.fit(Some(content_width));
            }
        }
        self.needs_layout = false;
        self.changed = true;
    }

    pub fn paint(&mut self, scale: f32, atlas: &mut GlyphAtlas) -> DisplayList {
        let mut damage = std::mem::take(&mut self.damage);
        let mut motions = std::mem::take(&mut self.motions);
        damage.begin();
        motions.begin();
        let mut painter = Painter {
            scene: self,
            scale,
            atlas,
            damage: &mut damage,
            motions: &mut motions,
            pointer: self.pointer(),
            list: DisplayList::default(),
        };
        painter.node(
            self.root,
            Placement {
                origin: (0.0, 0.0),
                affine: Affine::IDENTITY,
                opacity: 1.0,
                group: Group::default(),
                typography: ResolvedTypography::default(),
            },
        );
        let mut list = painter.list;
        damage.finish(&mut list);
        motions.finish();
        self.damage = damage;
        self.motions = motions;
        list
    }

    pub(crate) fn data_mut(&mut self, node: Node) -> &mut NodeData {
        self.tree
            .get_node_context_mut(node.0)
            .expect("every node carries its data")
    }
}
