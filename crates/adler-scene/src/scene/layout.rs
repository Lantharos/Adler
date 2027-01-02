use adler_text::TextSystem;
use taffy::prelude::TaffyMaxContent;
use taffy::{AvailableSpace, NodeId, Size};

use crate::element::share_of_room;
use crate::{Node, Scene};

impl Scene {
    pub fn compute(
        &mut self,
        root: Node,
        size: Option<(f32, f32)>,
        text_system: &mut TextSystem,
    ) -> bool {
        let surface = self.surface_mut(root);
        if !surface.needs_layout && surface.size == size {
            return false;
        }
        surface.size = size;
        for index in 0..self.text_nodes.len() {
            let id = self.text_nodes[index];
            if self.top(id) != root.0 {
                continue;
            }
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
                text.layout = Some(text_system.layout(&text.content, style, &text.spans));
            }
        }
        let available = match size {
            Some((width, height)) => Size {
                width: AvailableSpace::Definite(width),
                height: AvailableSpace::Definite(height),
            },
            None => Size::MAX_CONTENT,
        };
        self.tree
            .compute_layout_with_measure(root.0, available, |inputs, _, data, style| {
                taffy::compute_leaf_layout(
                    inputs,
                    style,
                    |_, _| 0.0,
                    |_, available| {
                        let Some(layout) =
                            data.and_then(|data| data.text.as_mut()?.layout.as_mut())
                        else {
                            return Size::ZERO;
                        };
                        layout.fit(match available.width {
                            AvailableSpace::Definite(width) => Some(width.max(0.0)),
                            AvailableSpace::MinContent => Some(0.0),
                            AvailableSpace::MaxContent => None,
                        });
                        Size {
                            width: layout.width().ceil(),
                            height: layout.height().ceil(),
                        }
                    },
                )
            })
            .expect("layout of a valid tree succeeds");
        for index in 0..self.text_nodes.len() {
            let id = self.text_nodes[index];
            if self.top(id) != root.0 {
                continue;
            }
            let shares = share_of_room(self.tree.style(id).expect("text node has a style"));
            let room = self
                .tree
                .layout(id)
                .expect("text node is laid out")
                .content_box_size();
            if let Some(text) = self
                .tree
                .get_node_context_mut(id)
                .and_then(|data| data.text.as_mut())
                && let Some(layout) = text.layout.as_mut()
            {
                let width = match shares.x {
                    Some(_) => room.width.min(layout.natural_width().ceil()),
                    None => room.width,
                };
                layout.fit(Some(width));
                text.offset = [
                    (room.width - width) * shares.x.unwrap_or_default(),
                    (room.height - layout.height()) * shares.y.unwrap_or_default(),
                ];
            }
        }
        self.mark_spills(root.0);
        let surface = self.surface_mut(root);
        surface.needs_layout = false;
        surface.changed = true;
        true
    }

    pub fn content_size(&self, root: Node) -> (f32, f32) {
        let size = self.tree.layout(root.0).expect("roots are laid out").size;
        (size.width, size.height)
    }

    pub(crate) fn seen(&self, id: NodeId) -> bool {
        self.roots.values().any(|root| root.visible.contains(&id))
    }

    pub fn take_visibility(&mut self) -> Vec<(Node, bool)> {
        let mut changes = Vec::new();
        for (&id, reported) in &mut self.visibility {
            let visible = self.roots.values().any(|root| root.visible.contains(&id));
            if reported.replace(visible) != Some(visible) {
                changes.push((Node(id), visible));
            }
        }
        changes
    }

    pub fn take_layouts(&mut self) -> Vec<(Node, [f32; 2])> {
        let mut changed = Vec::new();
        for &id in &self.layout_listeners {
            if self
                .roots
                .get(&self.top(id))
                .is_none_or(|root| root.needs_layout)
            {
                continue;
            }
            let Ok(layout) = self.tree.layout(id) else {
                continue;
            };
            let size = [layout.size.width, layout.size.height];
            if self.reported.insert(id, size) != Some(size) {
                changed.push((Node(id), size));
            }
        }
        changed
    }
}
