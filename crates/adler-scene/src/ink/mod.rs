mod canvas;
mod stroke;

use taffy::NodeId;

use crate::{Node, Region, Scene};
pub use canvas::{Canvas, WeakCanvas};
use stroke::{Area, NOWHERE, join};
pub use stroke::{InkStyle, Sample, Stroke};

const MOUSE_PRESSURE: f32 = 0.6;
const EDGE: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkTool {
    pub pen: Option<InkStyle>,
    pub beneath: bool,
    pub erase_radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub pressure: f32,
    pub eraser: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Inked {
    Drawn(u32, Vec<Sample>),
    Erased(Vec<u32>),
}

enum Active {
    Drawing(usize),
    Erasing(Vec<u32>),
}

struct Drawn {
    stroke: Stroke,
    beneath: bool,
}

#[derive(Default)]
pub(crate) struct Ink {
    pub(crate) tool: Option<InkTool>,
    strokes: Vec<Drawn>,
    active: Option<Active>,
    pending: Option<Area>,
    canvas: Option<Canvas>,
    scale: f32,
    pub(crate) damage: Region,
}

impl Ink {
    fn ordered(&self) -> impl Iterator<Item = &Stroke> {
        let layer = |beneath: bool| {
            self.strokes
                .iter()
                .filter(move |drawn| drawn.beneath == beneath && drawn.stroke.shown)
                .map(|drawn| &drawn.stroke)
        };
        layer(true).chain(layer(false))
    }

    fn changed(&mut self, area: Area) {
        self.pending = Some(self.pending.map_or(area, |pending| join(pending, area)));
    }

    pub(crate) fn canvas(&self) -> Option<&Canvas> {
        self.canvas.as_ref()
    }

    pub(crate) fn prepare(&mut self, size: (u32, u32), scale: f32) {
        let fits = self
            .canvas
            .as_ref()
            .is_some_and(|canvas| (canvas.width, canvas.height) == size && self.scale == scale);
        if !fits {
            self.scale = scale;
            self.canvas = Canvas::new(size.0, size.1);
            self.pending = None;
            if let Some(canvas) = &self.canvas {
                canvas.redraw(
                    Region::new(0, 0, size.0 as i32, size.1 as i32),
                    scale,
                    self.ordered(),
                );
            }
            return;
        }
        let (Some(area), Some(canvas)) = (self.pending.take(), &self.canvas) else {
            return;
        };
        let region = Region::new(
            ((area[0] - EDGE) * scale).floor() as i32,
            ((area[1] - EDGE) * scale).floor() as i32,
            ((area[2] + EDGE) * scale).ceil() as i32,
            ((area[3] + EDGE) * scale).ceil() as i32,
        )
        .intersect(Region::new(0, 0, size.0 as i32, size.1 as i32));
        if region.is_empty() {
            return;
        }
        canvas.redraw(region, scale, self.ordered());
        self.damage = self.damage.union(region);
    }

    fn begin(&mut self, at: (f32, f32), pen: Option<Pen>) {
        let Some(tool) = self.tool else {
            return;
        };
        match tool.pen {
            Some(style) if !pen.is_some_and(|pen| pen.eraser) => {
                self.strokes.push(Drawn {
                    stroke: Stroke::new(style),
                    beneath: tool.beneath,
                });
                self.active = Some(Active::Drawing(self.strokes.len() - 1));
                self.extend(at, pen);
            }
            _ => {
                self.active = Some(Active::Erasing(Vec::new()));
                self.erase(at, tool.erase_radius);
            }
        }
    }

    fn extend(&mut self, (x, y): (f32, f32), pen: Option<Pen>) {
        match &self.active {
            Some(Active::Drawing(index)) => {
                let pressure = pen.map_or(MOUSE_PRESSURE, |pen| pen.pressure);
                let area = self.strokes[*index].stroke.add(Sample { x, y, pressure });
                self.changed(area);
            }
            Some(Active::Erasing(_)) => {
                let radius = self.tool.map_or(0.0, |tool| tool.erase_radius);
                self.erase((x, y), radius);
            }
            None => {}
        }
    }

    fn erase(&mut self, (x, y): (f32, f32), radius: f32) {
        let mut touched = NOWHERE;
        let mut erased = Vec::new();
        for (index, drawn) in self.strokes.iter_mut().enumerate() {
            if drawn.stroke.shown && drawn.stroke.touches(x, y, radius) {
                drawn.stroke.shown = false;
                touched = join(touched, drawn.stroke.area());
                erased.push(index as u32);
            }
        }
        if erased.is_empty() {
            return;
        }
        self.changed(touched);
        if let Some(Active::Erasing(all)) = &mut self.active {
            all.extend(erased);
        }
    }

    fn end(&mut self) -> Option<Inked> {
        match self.active.take()? {
            Active::Drawing(index) => Some(Inked::Drawn(
                index as u32,
                self.strokes[index].stroke.samples().to_vec(),
            )),
            Active::Erasing(erased) if erased.is_empty() => None,
            Active::Erasing(erased) => Some(Inked::Erased(erased)),
        }
    }

    fn show(&mut self, strokes: &[u32], shown: bool) {
        let mut touched = NOWHERE;
        for &index in strokes {
            if let Some(drawn) = self.strokes.get_mut(index as usize)
                && drawn.stroke.shown != shown
            {
                drawn.stroke.shown = shown;
                touched = join(touched, drawn.stroke.area());
            }
        }
        if touched != NOWHERE {
            self.changed(touched);
        }
    }
}

impl Scene {
    pub fn set_ink(&mut self, node: Node, tool: Option<InkTool>) {
        let data = self.data_mut(node);
        if data.ink.is_none() {
            self.ink_nodes.push(node.0);
        }
        self.data_mut(node).ink.get_or_insert_default().tool = tool;
    }

    pub fn show_ink(&mut self, node: Node, strokes: &[u32], shown: bool) {
        if let Some(ink) = &mut self.data_mut(node).ink {
            ink.show(strokes, shown);
            self.touch(node.0);
        }
    }

    pub fn set_pen(&mut self, pen: Option<Pen>) {
        self.pen = pen;
    }

    pub fn take_inked(&mut self) -> Vec<(Node, Inked)> {
        std::mem::take(&mut self.inked)
    }

    pub(crate) fn inking_under(&self) -> Option<NodeId> {
        self.lineage(self.hovered)
            .into_iter()
            .find(|&id| self.inks_at(id))
    }

    pub(crate) fn inks_at(&self, id: NodeId) -> bool {
        self.tree
            .get_node_context(id)
            .and_then(|data| data.ink.as_ref())
            .is_some_and(|ink| ink.tool.is_some())
    }

    fn ink_point(&self, id: NodeId) -> Option<(f32, f32)> {
        let (_, [x, y]) = self.pointer_at?;
        let [left, top, _, _] = self.rect(Node(id))?;
        Some((x - left, y - top))
    }

    pub(crate) fn ink(&mut self, id: NodeId, step: impl FnOnce(&mut Ink, (f32, f32), Option<Pen>)) {
        let (Some(at), pen) = (self.ink_point(id), self.pen) else {
            return;
        };
        if let Some(ink) = &mut self.data_mut(Node(id)).ink {
            step(ink, at, pen);
            self.touch(id);
        }
    }

    pub(crate) fn begin_ink(&mut self, id: NodeId) {
        self.ink(id, Ink::begin);
    }

    pub(crate) fn extend_ink(&mut self, id: NodeId) {
        self.ink(id, Ink::extend);
    }

    pub(crate) fn end_ink(&mut self, id: NodeId) {
        let ended = self
            .data_mut(Node(id))
            .ink
            .as_deref_mut()
            .and_then(Ink::end);
        if let Some(inked) = ended {
            self.inked.push((Node(id), inked));
        }
    }

    pub(crate) fn prepare_inks(&mut self, root: NodeId, scale: f32) {
        for index in 0..self.ink_nodes.len() {
            let id = self.ink_nodes[index];
            if self.top(id) != root {
                continue;
            }
            let Some([x, y, width, height]) = self.rect(Node(id)) else {
                continue;
            };
            let left = (x * scale).round().max(0.0) as u32;
            let top = (y * scale).round().max(0.0) as u32;
            let right = ((x + width) * scale).round().max(0.0) as u32;
            let bottom = ((y + height) * scale).round().max(0.0) as u32;
            let size = (right.saturating_sub(left), bottom.saturating_sub(top));
            if let Some(ink) = &mut self.data_mut(Node(id)).ink {
                ink.prepare(size, scale);
            }
        }
    }

    pub(crate) fn settle_inks(&mut self, root: NodeId) {
        for index in 0..self.ink_nodes.len() {
            let id = self.ink_nodes[index];
            if self.top(id) == root
                && let Some(ink) = &mut self.data_mut(Node(id)).ink
            {
                ink.damage = Region::default();
            }
        }
    }
}
