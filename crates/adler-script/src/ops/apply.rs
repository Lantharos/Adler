use adler_scene::taffy::Style;
use adler_scene::{Element, Picture, Scene};

use crate::ops::{Detached, Op, Pending};
use crate::props::RichText;
use crate::runtime::Script;

impl Script {
    /// Makes the scene what the script last asked for.
    pub fn apply(&mut self, scene: &mut Scene) {
        let ops = std::mem::take(
            &mut self
                .isolate
                .get_slot_mut::<Pending>()
                .expect("set at startup")
                .0,
        );
        for op in ops {
            match op {
                Op::Create(id) => {
                    let node = scene.create(Element::new(Style::default()));
                    self.nodes.insert(id, node);
                    self.ids.insert(node, id);
                }
                Op::Style(id, props) => {
                    let Some(&node) = self.nodes.get(&id) else {
                        continue;
                    };
                    scene.set_layout(node, props.layout);
                    scene.set_visual(node, props.visual);
                    scene.set_states(node, props.variants);
                    scene.set_motion(node, props.motion);
                    scene.set_typography(node, props.typography);
                }
                Op::RichText(id, text) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        let RichText {
                            content,
                            spans,
                            colors,
                        } = *text;
                        scene.set_rich_text(node, &content, spans, colors);
                    }
                }
                Op::Selectable(id, color) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_selectable(node, color);
                    }
                }
                Op::SelectAll(id) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.select_all(node);
                    }
                }
                Op::Text(id, content) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_text(node, &content);
                    }
                }
                Op::Append(parent, child) | Op::Insert(parent, child, _)
                    if self.detached.contains_key(&child) =>
                {
                    if let (Some(&node), Some(&owner)) =
                        (self.nodes.get(&child), self.nodes.get(&parent))
                    {
                        self.detached[&child].attach(scene, node, child);
                        scene.set_surface_owner(node, owner);
                    }
                }
                Op::Append(parent, child) => {
                    let (Some(&parent_node), Some(&child_node)) =
                        (self.nodes.get(&parent), self.nodes.get(&child))
                    else {
                        continue;
                    };
                    match self.popups.get(&child) {
                        Some(&placement) => scene.add_popup(child_node, parent_node, placement),
                        None => scene.append(parent_node, child_node),
                    }
                }
                Op::Insert(parent, child, before) => {
                    let (Some(&parent_node), Some(&child_node)) =
                        (self.nodes.get(&parent), self.nodes.get(&child))
                    else {
                        continue;
                    };
                    match self.popups.get(&child) {
                        Some(&placement) => scene.add_popup(child_node, parent_node, placement),
                        None => {
                            if let Some(&before_node) = self.nodes.get(&before) {
                                scene.insert_before(parent_node, child_node, before_node);
                            }
                        }
                    }
                }
                Op::Popup(id, placement) => {
                    if self.popups.insert(id, placement).is_some()
                        && let Some(&node) = self.nodes.get(&id)
                    {
                        scene.update_popup(node, placement);
                    }
                }
                Op::Decoration(id, toplevel) => {
                    self.detached.insert(id, Detached::Decoration(toplevel));
                }
                Op::Sheet(id, toplevel, top) => {
                    self.detached.insert(id, Detached::Sheet(toplevel, top));
                    if let Some(&node) = self.nodes.get(&id)
                        && scene.holds_sheet(node)
                    {
                        scene.add_sheet(node, toplevel, top);
                    }
                }
                Op::Cover(id, output) => {
                    self.detached.insert(id, Detached::Cover(output));
                }
                Op::Layer(id, placement) => {
                    self.detached.insert(id, Detached::Layer(placement));
                    if let Some(&node) = self.nodes.get(&id)
                        && scene.holds_layer(node)
                    {
                        scene.place_layer(node, id, placement);
                    }
                }
                Op::Remove(id) => {
                    let Some(&node) = self.nodes.get(&id) else {
                        continue;
                    };
                    let removed = scene.remove(node);
                    for node in removed {
                        if let Some(id) = self.ids.remove(&node) {
                            self.nodes.remove(&id);
                            self.frames.remove(node);
                            self.editors().remove(id);
                            self.popups.remove(&id);
                            self.detached.remove(&id);
                        }
                    }
                    self.represented
                        .retain(|_, shown| self.ids.contains_key(shown));
                }
                Op::Mount(id) if self.detached.contains_key(&id) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        self.detached[&id].attach(scene, node, id);
                    }
                }
                Op::Mount(id) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.append(scene.root(), node);
                    }
                }
                Op::Accessibility(id, info) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_accessibility(node, info);
                    }
                }
                Op::Focus(id, ring, color) => {
                    let ring = self.nodes.get(&ring).copied().zip(color);
                    scene.set_focus(self.nodes.get(&id).copied(), ring);
                }
                Op::Square(square) => scene.set_square(square),
                Op::Listen(id, listen) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.listen(node, listen);
                    }
                }
                Op::Image(id, source, fit, tint, pixelated) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        let source = if let Some(name) = source.strip_prefix("frame:") {
                            self.frames.bind(node, name, fit, tint, pixelated)
                        } else {
                            self.frames.remove(node);
                            self.picture(&source)
                        };
                        let picture = source.map(|source| Picture {
                            source,
                            fit,
                            tint,
                            pixelated,
                        });
                        scene.set_image(node, picture);
                    }
                }
                Op::Preview(id, toplevel) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_preview(node, toplevel);
                    }
                }
                Op::Ink(id, tool) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_ink(node, tool);
                    }
                }
                Op::ShowInk(id, strokes, shown) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.show_ink(node, &strokes, shown);
                    }
                }
                Op::Grid(id, view) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_grid(node, view);
                    }
                }
                Op::Graph(id, view) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_graph(node, view);
                    }
                }
                Op::Screen(id, view) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_screen(node, view);
                    }
                }
                Op::Editor(id, props) => self.set_editor(scene, id, *props),
                Op::FocusEditor(id, focused, blinking) => self.focus_editor(id, focused, blinking),
                Op::Reshape => scene.reshape(),
                Op::Represent(id, toplevel) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        self.represented.insert(toplevel, node);
                    }
                }
            }
        }
        self.redraw_editors(scene);
    }
}
