use adler_text::{GlyphAtlas, TextLayout, TextStyle, TextSystem};
use taffy::{AvailableSpace, NodeId, Size, Style, TaffyTree};

use crate::damage::DamageTracker;
use crate::element::{Element, ElementText, States};
use crate::{Color, DisplayList, Visual};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Node(pub(crate) NodeId);

pub(crate) struct Text {
    pub(crate) content: String,
    pub(crate) style: TextStyle,
    pub(crate) color: Color,
    pub(crate) layout: Option<TextLayout>,
}

pub(crate) struct NodeData {
    pub(crate) visual: Visual,
    pub(crate) states: States,
    pub(crate) text: Option<Text>,
}

pub struct Scene {
    pub(crate) tree: TaffyTree<NodeData>,
    pub(crate) root: NodeId,
    text_nodes: Vec<NodeId>,
    pub(crate) hovered: Option<NodeId>,
    pub(crate) pressed: Option<NodeId>,
    damage: DamageTracker,
    size: (f32, f32),
    needs_layout: bool,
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
                    text: None,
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
            size: (0.0, 0.0),
            needs_layout: true,
            changed: true,
        }
    }

    pub fn root(&self) -> Node {
        Node(self.root)
    }

    pub fn add(&mut self, parent: Node, element: Element) -> Node {
        let text = element.text.map(
            |ElementText {
                 content,
                 style,
                 color,
             }| Text {
                content,
                style,
                color,
                layout: None,
            },
        );
        let has_text = text.is_some();
        let id = self
            .tree
            .new_leaf_with_context(
                element.layout,
                NodeData {
                    visual: element.visual,
                    states: element.states,
                    text,
                },
            )
            .expect("taffy accepts new leaves");
        self.tree
            .add_child(parent.0, id)
            .expect("parent belongs to this scene");
        if has_text {
            self.text_nodes.push(id);
        }
        self.needs_layout = true;
        Node(id)
    }

    pub fn set_visual(&mut self, node: Node, visual: Visual) {
        let data = self.data_mut(node);
        if data.visual != visual {
            data.visual = visual;
            self.changed = true;
        }
    }

    pub fn set_text(&mut self, node: Node, content: &str) {
        let text = self
            .data_mut(node)
            .text
            .as_mut()
            .expect("node was created with text");
        if text.content != content {
            text.content = content.to_owned();
            text.layout = None;
            self.tree
                .mark_dirty(node.0)
                .expect("node belongs to this scene");
            self.needs_layout = true;
        }
    }

    pub(crate) fn mark_changed(&mut self) {
        self.changed = true;
    }

    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed) | self.needs_layout
    }

    pub fn compute(&mut self, width: f32, height: f32, text_system: &mut TextSystem) {
        if !self.needs_layout && self.size == (width, height) {
            return;
        }
        self.size = (width, height);
        for &id in &self.text_nodes {
            let text = self
                .tree
                .get_node_context_mut(id)
                .and_then(|data| data.text.as_mut());
            if let Some(text) = text.filter(|text| text.layout.is_none()) {
                text.layout = Some(text_system.layout(&text.content, text.style));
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
        let mut list = DisplayList::default();
        let mut damage = std::mem::take(&mut self.damage);
        damage.begin();
        crate::paint::node(
            self,
            self.root,
            (0.0, 0.0),
            scale,
            atlas,
            &mut damage,
            &mut list,
        );
        damage.finish(&mut list);
        self.damage = damage;
        list
    }

    fn data_mut(&mut self, node: Node) -> &mut NodeData {
        self.tree
            .get_node_context_mut(node.0)
            .expect("every node carries its data")
    }
}
