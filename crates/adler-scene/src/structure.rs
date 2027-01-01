use std::collections::HashSet;

use taffy::{NodeId, Style, TraversePartialTree};

use crate::element::ElementText;
use crate::pictures::Shown;
use crate::scene::{NodeData, Text};
use adler_text::TextSpan;

use crate::{Color, Element, Motion, Node, Picture, Pictures, Scene, Source, Typography, Visual};

impl Scene {
    pub fn create(&mut self, element: Element) -> Node {
        let (typography, text) = match element.text {
            Some(ElementText {
                content,
                style,
                color,
            }) => (
                Typography {
                    named_family: style.named_family,
                    size: Some(style.size),
                    weight: Some(style.weight),
                    align: Some(style.align),
                    truncate: Some(style.truncate),
                    tracking: Some(style.tracking),
                    line_height: style.line_height,
                    tabular: Some(style.tabular),
                    family: Some(style.family),
                    color: Some(color),
                    ..Typography::default()
                },
                Some(Text {
                    content,
                    spans: Vec::new(),
                    colors: Vec::new(),
                    layout: None,
                    offset: [0.0; 2],
                }),
            ),
            None => (Typography::default(), None),
        };
        let has_text = text.is_some();
        let id = self
            .tree
            .new_leaf_with_context(
                element.layout,
                NodeData {
                    visual: element.visual,
                    states: element.states,
                    typography,
                    text,
                    image: element.image,
                    motion: Motion::default(),
                    preview: None,
                    accessibility: None,
                    ink: None,
                    grid: None,
                    screen: None,
                    graph: None,
                    spills: false,
                },
            )
            .expect("taffy accepts new leaves");
        if has_text {
            self.text_nodes.push(id);
        }
        Node(id)
    }

    pub fn add(&mut self, parent: Node, element: Element) -> Node {
        let node = self.create(element);
        self.append(parent, node);
        node
    }

    /// Takes a node out of where it was, on its way to a parent.
    fn leave(&mut self, parent: Node, child: Node) {
        if let Some(previous) = self.tree.parent(child.0) {
            let _ = self.tree.remove_child(previous, child.0);
            if previous != parent.0 {
                self.touch_layout(previous);
            }
        }
    }

    pub fn append(&mut self, parent: Node, child: Node) {
        self.leave(parent, child);
        self.tree
            .add_child(parent.0, child.0)
            .expect("both nodes belong to this scene");
        self.touch_layout(parent.0);
    }

    pub fn insert_before(&mut self, parent: Node, child: Node, before: Node) {
        if child == before {
            return;
        }
        self.leave(parent, child);
        let index = self
            .tree
            .child_ids(parent.0)
            .position(|sibling| sibling == before.0)
            .expect("the anchor is a child of this parent");
        self.tree
            .insert_child_at_index(parent.0, index, child.0)
            .expect("both nodes belong to this scene");
        self.touch_layout(parent.0);
    }

    pub fn remove(&mut self, node: Node) -> Vec<Node> {
        if let Some(parent) = self.tree.parent(node.0) {
            self.touch_layout(parent);
        }
        let mut doomed = vec![node.0];
        let mut next = 0;
        while let Some(&id) = doomed.get(next) {
            doomed.extend(self.tree.child_ids(id));
            doomed.extend(self.owned_by(id));
            next += 1;
        }
        let gone_set: HashSet<NodeId> = doomed.iter().copied().collect();
        let outlasting = |hovered| {
            self.lineage(hovered)
                .into_iter()
                .find(|id| !gone_set.contains(id))
        };
        let hovered = outlasting(self.hovered);
        let other_hovered = outlasting(self.other.hovered);
        self.roots.retain(|id, _| !gone_set.contains(id));
        for &id in doomed.iter().rev() {
            self.tree.remove(id).expect("node belongs to this scene");
        }
        self.text_nodes.retain(|id| !gone_set.contains(id));
        self.selecting.forget(|id| gone_set.contains(&id));
        self.hovered_span = self.hovered_span.filter(|(id, _)| !gone_set.contains(id));
        self.shown_pictures.retain(|id, _| !gone_set.contains(id));
        self.layout_listeners.retain(|id| !gone_set.contains(id));
        self.visibility.retain(|id, _| !gone_set.contains(id));
        self.placed.retain(|id| !gone_set.contains(id));
        self.reported.retain(|id, _| !gone_set.contains(id));
        self.ink_nodes.retain(|id| !gone_set.contains(id));
        self.grid_nodes.retain(|id| !gone_set.contains(id));
        self.grid_fits.retain(|id, _| !gone_set.contains(id));
        self.screen_nodes.retain(|id| !gone_set.contains(id));
        self.other.file_target = gone(self.other.file_target, &gone_set);
        self.other.inking = gone(self.other.inking, &gone_set);
        self.other.pressed = gone(self.other.pressed, &gone_set);
        self.other.hovered = other_hovered;
        if self
            .other
            .drag
            .as_ref()
            .is_some_and(|drag| gone_set.contains(&drag.node))
        {
            self.other.drag = None;
        }
        self.other
            .grab
            .take_if(|grab| gone_set.contains(&grab.node));
        self.other.pointer_at = self
            .other
            .pointer_at
            .filter(|(root, _)| !gone_set.contains(&root.0));
        self.inking = gone(self.inking, &gone_set);
        self.file_target = gone(self.file_target, &gone_set);
        if self
            .drag
            .as_ref()
            .is_some_and(|drag| gone_set.contains(&drag.node))
        {
            self.drag = None;
        }
        self.grab.take_if(|grab| gone_set.contains(&grab.node));
        self.focus = gone(self.focus, &gone_set);
        self.ring = self.ring.filter(|(id, _)| !gone_set.contains(id));
        self.hovered = hovered;
        self.pressed = gone(self.pressed, &gone_set);
        doomed.into_iter().map(Node).collect()
    }

    pub fn set_layout(&mut self, node: Node, layout: Style) {
        if self.tree.style(node.0).is_ok_and(|style| style == &layout) {
            return;
        }
        self.tree
            .set_style(node.0, layout)
            .expect("node belongs to this scene");
        self.touch_layout(node.0);
    }

    pub fn set_image(&mut self, node: Node, image: Option<Picture>) {
        let data = self.data_mut(node);
        if data.image == image {
            return;
        }
        let stored = matches!(
            image,
            Some(Picture {
                source: Source::Stored(_),
                ..
            })
        );
        data.image = image;
        if !stored {
            self.shown_pictures.remove(&node.0);
        } else if let Some(shown) = self.shown_pictures.get_mut(&node.0) {
            shown.look_again();
        }
        self.touch(node.0);
    }

    pub fn pictures_ready(&mut self, pictures: &mut Pictures) {
        self.pictures_finished(&pictures.finished());
    }

    pub(crate) fn pictures_finished(&mut self, finished: &[u64]) -> Vec<NodeId> {
        self.look_again(|_, shown| shown.awaits(finished))
    }

    pub fn reload_pictures(
        &mut self,
        pictures: &mut Pictures,
        changed: impl Fn(&str, bool) -> bool,
    ) {
        pictures.forget_where(&changed);
        self.look_again(|source, shown| changed(source, shown.failed()));
    }

    fn look_again(&mut self, wanted: impl Fn(&str, &Shown) -> bool) -> Vec<NodeId> {
        let mut found = Vec::new();
        for (&id, shown) in &mut self.shown_pictures {
            let Some(Picture {
                source: Source::Stored(source),
                ..
            }) = &self
                .tree
                .get_node_context(id)
                .expect("every node carries its data")
                .image
            else {
                continue;
            };
            if wanted(source, shown) {
                shown.look_again();
                found.push(id);
            }
        }
        for &id in &found {
            self.touch(id);
        }
        found
    }

    pub fn set_preview(&mut self, node: Node, toplevel: u32) {
        self.data_mut(node).preview = Some(toplevel);
        self.touch(node.0);
    }

    pub fn set_visual(&mut self, node: Node, visual: Visual) {
        let data = self.data_mut(node);
        if data.visual != visual {
            data.visual = visual;
            self.touch(node.0);
        }
    }

    pub fn set_text(&mut self, node: Node, content: &str) {
        self.set_rich_text(node, content, Vec::new(), Vec::new());
    }

    /// Sets a text whose spans can look different, each with its own color.
    pub fn set_rich_text(
        &mut self,
        node: Node,
        content: &str,
        spans: Vec<TextSpan>,
        colors: Vec<Option<Color>>,
    ) {
        match &mut self.data_mut(node).text {
            Some(text) if text.content == content && text.spans == spans => {
                if text.colors != colors {
                    text.colors = colors;
                    self.touch(node.0);
                }
                return;
            }
            Some(text) => {
                text.content = content.to_owned();
                text.spans = spans;
                text.colors = colors;
            }
            slot @ None => {
                *slot = Some(Text {
                    content: content.to_owned(),
                    spans,
                    colors,
                    layout: None,
                    offset: [0.0; 2],
                });
                self.text_nodes.push(node.0);
            }
        }
        self.selecting.forget(|id| id == node.0);
        self.relayout_text(node);
    }

    fn relayout_text(&mut self, node: Node) {
        if let Some(text) = &mut self.data_mut(node).text {
            text.layout = None;
            self.tree
                .mark_dirty(node.0)
                .expect("node belongs to this scene");
            self.touch_layout(node.0);
        }
    }
}

fn gone(slot: Option<NodeId>, doomed: &HashSet<NodeId>) -> Option<NodeId> {
    slot.filter(|id| !doomed.contains(id))
}
