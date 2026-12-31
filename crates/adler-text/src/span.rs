use std::ops::Range;

use parley::{Affinity, Cursor, Selection};

use crate::TextLayout;

/// Which span a glyph belongs to, counted from one. Text outside every span has none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Within(pub(crate) u32);

/// A part of a text that looks different from the rest of it.
#[derive(Clone, Debug, PartialEq)]
pub struct TextSpan {
    pub range: Range<usize>,
    pub weight: Option<f32>,
    pub mono: bool,
    pub italic: bool,
}

impl TextLayout {
    fn inside(&self, [x, y]: [f32; 2]) -> (f32, f32) {
        (x - self.shift(), y)
    }

    /// The byte in the text closest to a point, from the layout's top left corner.
    pub fn index_at(&self, point: [f32; 2]) -> usize {
        let (x, y) = self.inside(point);
        Cursor::from_point(&self.layout, x, y).index()
    }

    pub fn word_at(&self, point: [f32; 2]) -> Range<usize> {
        let (x, y) = self.inside(point);
        Selection::word_from_point(&self.layout, x, y).text_range()
    }

    /// The boxes behind a range of the text, as x, y, width and height, one for each line it is on.
    pub fn behind(&self, range: Range<usize>) -> impl Iterator<Item = [f32; 4]> {
        let edge = |index, affinity| Cursor::from_byte_index(&self.layout, index, affinity);
        let selection = Selection::new(
            edge(range.start, Affinity::Downstream),
            edge(range.end, Affinity::Upstream),
        );
        let (shift, width) = (self.shift(), self.max_width.unwrap_or(f32::INFINITY));
        selection
            .geometry(&self.layout)
            .into_iter()
            .map(move |(line, _)| {
                let left = (line.x0 as f32 + shift).min(width);
                let right = (line.x1 as f32 + shift).min(width);
                [
                    left,
                    line.y0 as f32,
                    right - left,
                    (line.y1 - line.y0) as f32,
                ]
            })
    }
}
