use std::ops::Range;
use std::time::{Duration, Instant};

use taffy::{NodeId, TraversePartialTree};

use crate::paint::{Drawn, Painter, pixels};
use crate::{Color, Listen, Node, Quad, Scene};

const MULTI_CLICK: Duration = Duration::from_millis(400);
const MULTI_CLICK_SLOP: f32 = 5.0;

#[derive(Clone, Copy, PartialEq)]
enum Grain {
    Character,
    Word,
    Paragraph,
}

#[derive(Clone)]
struct Spot {
    node: NodeId,
    range: Range<usize>,
}

struct Press {
    at: Instant,
    point: [f32; 2],
    grain: Grain,
}

struct Selection {
    area: NodeId,
    grain: Grain,
    anchor: Spot,
    selected: Vec<(NodeId, Range<usize>)>,
}

#[derive(Default)]
pub(crate) struct Selecting {
    color: Color,
    selection: Option<Selection>,
    press: Option<Press>,
    changed: bool,
}

impl Selecting {
    pub(crate) fn within(&self, id: NodeId) -> Option<Range<usize>> {
        let selected = &self.selection.as_ref()?.selected;
        let (_, range) = selected.iter().find(|(node, _)| *node == id)?;
        Some(range.clone())
    }

    fn holds(&self, id: NodeId) -> bool {
        self.selection
            .as_ref()
            .is_some_and(|selection| selection.area == id)
            || self.within(id).is_some()
    }

    pub(crate) fn forget(&mut self, gone: impl Fn(NodeId) -> bool) {
        let lost = self.selection.as_ref().is_some_and(|selection| {
            gone(selection.area)
                || gone(selection.anchor.node)
                || selection.selected.iter().any(|&(id, _)| gone(id))
        });
        if lost {
            self.selection = None;
            self.changed = true;
        }
    }
}

impl Scene {
    /// Lets the text inside a node be selected by dragging over it.
    pub fn set_selectable(&mut self, node: Node, color: Color) {
        self.listen(node, Listen::Select);
        self.selecting.color = color;
        if self.selecting.holds(node.0) {
            self.touch(node.0);
        }
    }

    pub fn select_all(&mut self, area: Node) {
        let texts = self.texts_in(area.0);
        let Some(&first) = texts.first() else {
            return;
        };
        let selected: Vec<_> = texts
            .iter()
            .map(|&id| (id, 0..self.content(id).len()))
            .collect();
        self.selecting.selection = Some(Selection {
            area: area.0,
            grain: Grain::Character,
            anchor: Spot {
                node: first,
                range: 0..0,
            },
            selected,
        });
        self.selecting.changed = true;
        self.touch(area.0);
    }

    /// What is selected now, once after each change that is finished.
    pub fn take_selected(&mut self) -> Option<String> {
        if self.selects() || !std::mem::take(&mut self.selecting.changed) {
            return None;
        }
        let Some(selection) = &self.selecting.selection else {
            return Some(String::new());
        };
        let mut text = String::new();
        let mut above: Option<[f32; 4]> = None;
        for (id, range) in &selection.selected {
            let place = self.rect(Node(*id)).unwrap_or_default();
            if let Some([_, top, _, height]) = above {
                let beside = place[1] < top + height && top < place[1] + place[3];
                text.push(if beside { ' ' } else { '\n' });
            }
            text.push_str(&self.content(*id)[range.clone()]);
            above = Some(place);
        }
        Some(text)
    }

    pub(crate) fn begin_selection(&mut self, area: NodeId, root: Node, point: [f32; 2]) {
        let now = Instant::now();
        let grain = match &self.selecting.press {
            Some(last)
                if now.duration_since(last.at) <= MULTI_CLICK
                    && (point[0] - last.point[0]).hypot(point[1] - last.point[1])
                        <= MULTI_CLICK_SLOP =>
            {
                match last.grain {
                    Grain::Character => Grain::Word,
                    Grain::Word => Grain::Paragraph,
                    Grain::Paragraph => Grain::Character,
                }
            }
            _ => Grain::Character,
        };
        self.selecting.press = Some(Press {
            at: now,
            point,
            grain,
        });
        self.clear_selection(None);
        let Some(anchor) = self.spot_at(area, root, point, grain) else {
            return;
        };
        self.selecting.selection = Some(Selection {
            area,
            grain,
            anchor,
            selected: Vec::new(),
        });
        self.extend_selection(root, point);
    }

    pub(crate) fn extend_selection(&mut self, root: Node, point: [f32; 2]) {
        let Some(selection) = &self.selecting.selection else {
            return;
        };
        let (area, anchor) = (selection.area, selection.anchor.clone());
        let Some(head) = self.spot_at(area, root, point, selection.grain) else {
            return;
        };
        let texts = self.texts_in(area);
        let order = |spot: &Spot| texts.iter().position(|&id| id == spot.node);
        let (Some(from), Some(to)) = (order(&anchor), order(&head)) else {
            return;
        };
        let [first, last] = if (from, anchor.range.start) <= (to, head.range.start) {
            [(from, &anchor), (to, &head)]
        } else {
            [(to, &head), (from, &anchor)]
        };
        let selected = (first.0..=last.0)
            .map(|index| {
                let id = texts[index];
                let start = if index == first.0 {
                    first.1.range.start
                } else {
                    0
                };
                let end = if index == last.0 {
                    last.1
                        .range
                        .end
                        .max(first.1.range.end * usize::from(first.0 == last.0))
                } else {
                    self.content(id).len()
                };
                (id, start..end)
            })
            .filter(|(_, range)| !range.is_empty())
            .collect::<Vec<_>>();
        let selection = self
            .selecting
            .selection
            .as_mut()
            .expect("it was there just above");
        if selection.selected != selected {
            selection.selected = selected;
            self.selecting.changed = true;
            self.touch(area);
        }
    }

    /// Forgets the selection, or only the one on `root`.
    pub(crate) fn clear_selection(&mut self, root: Option<Node>) {
        let Some(area) = self.selecting.selection.as_ref().map(|found| found.area) else {
            return;
        };
        if root.is_none_or(|root| self.top(area) == root.0) {
            self.selecting.selection = None;
            self.selecting.changed = true;
            self.touch(area);
        }
    }

    /// The text in an area closest to a point, and the piece of it the point is on.
    fn spot_at(&self, area: NodeId, root: Node, point: [f32; 2], grain: Grain) -> Option<Spot> {
        let outside = |at: f32, size: f32| (-at).max(at - size).max(0.0);
        let (node, at) = self
            .texts_in(area)
            .into_iter()
            .filter_map(|id| {
                let [x, y] = self.point_in(id, root, point)?;
                let size = self.tree.layout(id).ok()?.size;
                Some((
                    id,
                    [x, y],
                    [outside(y, size.height), outside(x, size.width)],
                ))
            })
            .min_by(|(.., a), (.., b)| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])))
            .map(|(id, at, _)| (id, at))?;
        let range = match grain {
            Grain::Paragraph => 0..self.content(node).len(),
            _ => {
                let place = self.in_text(node, at);
                let layout = self.text(node)?.layout.as_ref()?;
                if grain == Grain::Word {
                    layout.word_at(place)
                } else {
                    let index = layout.index_at(place);
                    index..index
                }
            }
        };
        Some(Spot { node, range })
    }

    pub(crate) fn in_text(&self, id: NodeId, [x, y]: [f32; 2]) -> [f32; 2] {
        let layout = self.tree.layout(id).expect("the text was laid out");
        let offset = self.text(id).map_or([0.0; 2], |text| text.offset);
        [
            x - layout.padding.left - layout.border.left - offset[0],
            y - layout.padding.top - layout.border.top - offset[1],
        ]
    }

    pub(crate) fn text(&self, id: NodeId) -> Option<&crate::scene::Text> {
        self.tree.get_node_context(id)?.text.as_ref()
    }

    fn content(&self, id: NodeId) -> &str {
        self.text(id).map_or("", |text| &text.content)
    }

    fn texts_in(&self, area: NodeId) -> Vec<NodeId> {
        let mut texts = Vec::new();
        let mut waiting = vec![area];
        while let Some(id) = waiting.pop() {
            if !self.content(id).is_empty() {
                texts.push(id);
            }
            let children = self.tree.child_count(id);
            waiting.extend((0..children).rev().map(|at| self.tree.get_child_id(id, at)));
        }
        texts
    }
}

impl Painter<'_> {
    /// Marks the selected part of a text whose content starts at `origin`.
    pub(crate) fn selected(&mut self, id: NodeId, origin: (f32, f32), scale: f32, drawn: &Drawn) {
        let selecting = &self.scene.selecting;
        let layout = self.scene.text(id).and_then(|text| text.layout.as_ref());
        let (Some(range), Some(layout)) = (selecting.within(id), layout) else {
            return;
        };
        let color = drawn.fade(selecting.color);
        for [x, y, width, height] in layout.behind(range) {
            let place = [origin.0 + x, origin.1 + y, width, height];
            let (rect, [cos, sin]) = drawn.affine.fold(pixels(place, scale));
            self.list.push_quad(Quad {
                rect,
                color,
                border_color: [0.0; 4],
                shape: [0.0, 0.0, cos, sin],
            });
        }
    }
}
