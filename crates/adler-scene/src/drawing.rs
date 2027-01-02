//! Things in a scene that lay themselves out and draw themselves, such as a text that is being edited.

use std::cell::RefCell;
use std::rc::Rc;

use adler_text::{AtlasGlyph, ColorGlyph, GlyphAtlas, TextStyle, TextSystem};
use taffy::NodeId;

use crate::grid::Placed;
use crate::motion::bounds;
use crate::paint::{UNSHADOWED, UNTINTED};
use crate::{Color, DisplayList, GlyphQuad, Image, ImageQuad, Node, Quad, Region, Scene};

/// The room a drawing has, and the looks it takes over from around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// In pixels of the interface.
    pub size: [f32; 2],
    /// The padding at the top, right, bottom and left.
    pub padding: [f32; 4],
    /// How many pixels of the screen a pixel of the interface is.
    pub scale: f32,
    pub style: TextStyle,
    pub color: Color,
}

/// A text that someone edits, as a screen reader gets to know it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Read {
    /// The text on screen, from the top.
    pub runs: Vec<ReadRun>,
    /// From where to where it is selected, where the caret then is.
    pub selection: Option<[ReadPlace; 2]>,
    pub several_lines: bool,
    pub read_only: bool,
}

/// Characters next to each other in one row. Places are from the top left of what it is in, in pixels of
/// the interface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReadRun {
    pub rect: [f32; 4],
    /// The text, with a line feed where its line ends.
    pub text: String,
    /// How many bytes of the text each character is, which are no more than [`MOST_READ`] characters.
    pub lengths: Vec<u8>,
    /// Where each character starts and how wide it is, from the left of the run.
    pub places: Vec<[f32; 2]>,
    /// The characters that words start with.
    pub words: Vec<u8>,
    pub right_to_left: bool,
    /// Whether the row goes on in the next run.
    pub goes_on: bool,
}

/// The place in front of a character of a run, or behind its last one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReadPlace {
    pub run: usize,
    pub character: usize,
}

/// A run has no more characters than this.
pub const MOST_READ: usize = 250;

pub trait Drawing {
    /// Lays it out for the next frame.
    fn show(&mut self, room: Room, system: &mut TextSystem);

    /// Gets what it draws into the atlas.
    fn prepare(&mut self, atlas: &mut GlyphAtlas);

    fn paint(&self, sketch: &mut Sketch);

    /// The frame it was painted for is done.
    fn settle(&mut self);

    /// Whether it needs another frame right after this one.
    fn moves(&self) -> bool;

    /// Where its caret is from its top left, in pixels of the interface.
    fn caret(&self) -> Option<[f32; 4]>;

    /// What it tells a screen reader.
    fn read(&self) -> Read;
}

/// What a drawing draws on. Places count from its top left, in pixels of the screen.
pub struct Sketch<'a> {
    list: &'a mut DisplayList,
    placed: Placed,
    outer: Region,
}

impl Sketch<'_> {
    fn shown(&self, rect: [f32; 4]) -> Region {
        let (rect, turn) = self.placed.fold(rect);
        Region::covering(bounds(rect, turn))
    }

    /// Says that something in this area looks different from the last frame.
    pub fn changed(&mut self, area: [f32; 4]) {
        let area = self.shown(area).intersect(self.outer);
        if !area.is_empty() {
            self.list.damage.push(area);
        }
    }

    /// Draws only inside this area from now on.
    pub fn clip(&mut self, area: [f32; 4]) {
        self.list.clip = self.outer.intersect(self.shown(area));
    }

    /// A rectangle with its color premultiplied.
    pub fn block(&mut self, rect: [f32; 4], color: [f32; 4], radius: f32) {
        self.quad(rect, color, [0.0; 4], [radius, 0.0]);
    }

    pub fn outline(&mut self, rect: [f32; 4], color: [f32; 4], radius: f32, width: f32) {
        self.quad(rect, [0.0; 4], color, [radius, width]);
    }

    fn quad(
        &mut self,
        rect: [f32; 4],
        color: [f32; 4],
        border: [f32; 4],
        [radius, width]: [f32; 2],
    ) {
        let (rect, [cos, sin]) = self.placed.fold(rect);
        let fade = |color: [f32; 4]| color.map(|channel| channel * self.placed.opacity);
        self.list.push_quad(Quad {
            rect,
            color: fade(color),
            border_color: fade(border),
            shape: [radius, width, cos, sin],
        });
    }

    pub fn glyph(&mut self, [x, y]: [f32; 2], glyph: &AtlasGlyph, color: [f32; 4]) {
        let (width, height) = (glyph.width as f32, glyph.height as f32);
        let (rect, [cos, sin]) = self.placed.fold([x, y, width, height]);
        self.list.push_glyph(GlyphQuad {
            rect,
            uv: [glyph.u as f32, glyph.v as f32, width, height],
            color: color.map(|channel| channel * self.placed.opacity),
            turn: [cos, sin, 0.0, 0.0],
        });
    }

    pub fn picture(&mut self, [x, y]: [f32; 2], glyph: &ColorGlyph) {
        let (rect, [cos, sin]) = self.placed.fold([x, y, glyph.size[0], glyph.size[1]]);
        let image = Image {
            id: glyph.id,
            width: glyph.width,
            height: glyph.height,
            pixels: glyph.pixels.clone(),
        };
        self.list.push_image(
            &image,
            ImageQuad {
                rect,
                uv: [0.0, 0.0, 1.0, 1.0],
                shape: [0.0, self.placed.opacity, cos, sin],
                tint: UNTINTED,
                shadow: UNSHADOWED,
            },
        );
    }
}

pub(crate) fn paint(drawing: &dyn Drawing, list: &mut DisplayList, placed: Placed) {
    let (before, rounding) = (list.clip, list.rounding);
    let (rect, turn) = placed.affine.fold(placed.rect);
    let outer = before.intersect(Region::covering(bounds(rect, turn)));
    list.clip = outer;
    drawing.paint(&mut Sketch {
        list,
        placed,
        outer,
    });
    list.clip = before;
    list.rounding = rounding;
}

impl Scene {
    /// Draws something in a node.
    pub fn set_drawing(&mut self, node: Node, drawing: Rc<RefCell<dyn Drawing>>) {
        self.drawings.insert(node.0, drawing);
        self.touch(node.0);
    }

    /// Says that what is drawn in a node looks different now.
    pub fn redraw(&mut self, node: Node) {
        self.touch(node.0);
    }

    fn drawings_in(&self, root: NodeId) -> Vec<(NodeId, Rc<RefCell<dyn Drawing>>)> {
        self.drawings
            .iter()
            .filter(|&(&id, _)| self.top(id) == root)
            .map(|(&id, drawing)| (id, drawing.clone()))
            .collect()
    }

    /// Lays out the drawings of a surface, once it has been laid out itself.
    pub fn show_drawings(&mut self, root: Node, scale: f32, system: &mut TextSystem) {
        for (id, drawing) in self.drawings_in(root.0) {
            let layout = self.tree.layout(id).expect("the drawing is laid out");
            let (padding, border) = (layout.padding, layout.border);
            let typography = self.resolved_typography(id);
            let room = Room {
                size: [layout.size.width, layout.size.height],
                padding: [
                    padding.top + border.top,
                    padding.right + border.right,
                    padding.bottom + border.bottom,
                    padding.left + border.left,
                ],
                scale,
                style: typography.style,
                color: typography.color,
            };
            drawing.borrow_mut().show(room, system);
        }
    }

    pub(crate) fn prepare_drawings(&mut self, root: NodeId, atlas: &mut GlyphAtlas) {
        for (_, drawing) in self.drawings_in(root) {
            drawing.borrow_mut().prepare(atlas);
        }
    }

    pub(crate) fn settle_drawings(&mut self, root: NodeId) {
        for (_, drawing) in self.drawings_in(root) {
            drawing.borrow_mut().settle();
        }
    }

    pub(crate) fn drawings_move(&self, root: NodeId) -> bool {
        self.drawings
            .iter()
            .any(|(&id, drawing)| self.top(id) == root && drawing.borrow().moves())
    }

    pub(crate) fn drawn_caret(&self, node: NodeId) -> Option<[f32; 4]> {
        self.drawings.get(&node)?.borrow().caret()
    }
}
