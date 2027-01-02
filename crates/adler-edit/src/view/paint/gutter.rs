use adler_scene::{GlyphAtlas, Rasterized, Sketch, TextSystem};

use crate::view::View;
use crate::view::layout::line::{Letter, Shown};
use crate::view::paint::scenery::Block;

/// The room around line numbers and the one for arrows, in pixels of the interface.
const BEFORE: f32 = 14.0;
const BETWEEN: f32 = 10.0;
const ARROWS: f32 = 14.0;
/// There is always room for this many digits.
const LEAST_DIGITS: u32 = 3;
/// How big an arrow is, and how thick its lines are, in pixels of the interface.
const ARROW: f32 = 8.0;
const STROKE: f32 = 1.4;

/// An arrow next to a line: open with its lines below, or closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Arrow {
    Open,
    Closed,
}

impl Arrow {
    /// How much of each pixel it covers, in a square.
    fn mask(self, size: u32, thickness: f32) -> Vec<u8> {
        let middle = (size - 1) as f32 * 0.5;
        let reach = size as f32 * 0.5 - thickness * 0.5 - 0.5;
        let covers = |x: u32, y: u32| {
            let (x, y) = (x as f32 - middle, y as f32 - middle);
            let (along, across) = match self {
                Self::Open => (y, x.abs()),
                Self::Closed => (x, y.abs()),
            };
            // From the tip, half of the way behind the middle, to the end of an arm.
            let (tip, end) = (reach * 0.5, [-reach * 0.5, reach]);
            let (toward, arm) = ([along - tip, across], [end[0] - tip, end[1]]);
            let length = arm[0] * arm[0] + arm[1] * arm[1];
            let share = ((toward[0] * arm[0] + toward[1] * arm[1]) / length).clamp(0.0, 1.0);
            let away = (toward[0] - arm[0] * share).hypot(toward[1] - arm[1] * share);
            ((thickness * 0.5 + 0.5 - away).clamp(0.0, 1.0) * 255.0) as u8
        };
        (0..size)
            .flat_map(|y| (0..size).map(move |x| covers(x, y)))
            .collect()
    }

    pub(crate) fn rasterize(self, scale: f32, atlas: &mut GlyphAtlas) -> Option<Rasterized> {
        let size = (ARROW * scale).round() as u32;
        let character = match self {
            Self::Open => '⌄',
            Self::Closed => '›',
        };
        let thickness = STROKE * scale;
        atlas.drawn((character, thickness.to_bits()), (size, size), || {
            self.mask(size, thickness)
        })
    }
}

impl View {
    pub(crate) fn gutter_width(&self, lines: usize, digit: f32, scale: f32) -> f32 {
        let digits = (lines.ilog10() + 1).max(LEAST_DIGITS) as f32;
        let numbers = if self.look.line_numbers {
            BEFORE + digits * digit + BETWEEN
        } else {
            0.0
        };
        ((numbers + self.arrows_width()) * scale).round()
    }

    fn arrows_width(&self) -> f32 {
        if self.look.folding { ARROWS } else { 0.0 }
    }

    /// Where the numbers end and the arrows start.
    pub(crate) fn arrows_left(&self) -> f32 {
        self.metrics.gutter - (self.arrows_width() * self.metrics.scale).round()
    }

    /// The arrow next to a block. The ones to fold show while the pointer is over them.
    pub(crate) fn arrow(&self, block: &Block) -> Option<Arrow> {
        match block.fold? {
            true => Some(Arrow::Closed),
            false => self.pointing.over_gutter().then_some(Arrow::Open),
        }
    }

    /// Lays out the numbers of the lines on screen, and forgets the others.
    pub(crate) fn number_lines(&mut self, system: &mut TextSystem) {
        let blocks = &self.scenery.blocks;
        let numbered = |line: usize| {
            blocks
                .iter()
                .any(|block| block.starts && block.line == line)
        };
        self.numbers.retain(|&line, _| numbered(line));
        let Some(room) = self.room.filter(|_| self.look.line_numbers) else {
            return;
        };
        for block in blocks.iter().filter(|block| block.starts) {
            let colors = &self.look.colors;
            let color = if block.current && self.focused {
                colors.current_number
            } else {
                colors.number
            };
            self.numbers
                .entry(block.line)
                .or_insert_with(|| {
                    let number = (block.line + 1).to_string();
                    Shown::plain(system.flow(&number, room.style, &[], None))
                })
                .set_tints(color.premultiplied(), Vec::new());
        }
    }

    /// The glyphs of a number, and where they start.
    pub(crate) fn number(&self, block: &Block) -> Option<(&[Letter], f32)> {
        let number = self.numbers.get(&block.line).filter(|_| block.starts)?;
        let scale = self.metrics.scale;
        let between = (BETWEEN * scale).round();
        let left = self.arrows_left() - between - (number.flow.width(0) * scale).round();
        Some((number.letters(), left))
    }

    pub(crate) fn draw_arrow(&self, sketch: &mut Sketch, block: &Block) {
        let Some(Rasterized::Mask(mask)) = self
            .arrow(block)
            .and_then(|arrow| self.arrows[usize::from(arrow == Arrow::Open)].clone())
        else {
            return;
        };
        let room = [self.metrics.gutter - self.arrows_left(), self.metrics.row];
        let x = self.arrows_left() + ((room[0] - mask.width as f32) * 0.5).round();
        let y = block.top + ((room[1] - mask.height as f32) * 0.5).round();
        sketch.glyph([x, y], &mask, self.look.colors.number.premultiplied());
    }
}
