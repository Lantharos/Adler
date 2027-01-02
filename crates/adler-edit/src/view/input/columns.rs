use std::ops::Range;

use adler_scene::FlowPlace;
use crop::iter::Graphemes;

use crate::document::{Caret, Inner, Text};
use crate::view::View;
use crate::view::layout::lines::Desk;

/// Lines further in than this aren't counted through for a column.
const FARTHEST: usize = 64 * 1024;

fn widths(graphemes: Graphemes<'_>, tab: usize) -> impl Iterator<Item = (usize, usize)> {
    let mut column = 0;
    graphemes.map(move |grapheme| {
        column += match &*grapheme {
            "\t" => tab - column % tab,
            _ => 1,
        };
        (grapheme.len(), column)
    })
}

impl Text {
    /// How many columns a place is from the start of its line.
    pub(crate) fn column(&self, at: usize, tab: usize) -> usize {
        let start = self.line_start(self.line_at(at));
        let from = start..self.floor(at.min(start + FARTHEST));
        widths(self.0.byte_slice(from).graphemes(), tab)
            .last()
            .map_or(0, |(_, column)| column)
    }

    /// The place in a line that is this many columns in, or its end.
    pub(crate) fn at_column(&self, line: usize, column: usize, tab: usize) -> usize {
        let Range { start, end } = self.line_range(line);
        let whole = self
            .0
            .byte_slice(start..self.floor(end.min(start + FARTHEST)));
        let length: usize = widths(whole.graphemes(), tab)
            .take_while(|&(_, past)| past <= column)
            .map(|(length, _)| length)
            .sum();
        start + length
    }
}

impl View {
    /// The place in a row that is closest to a distance from the left of the text, in pixels of the
    /// interface.
    pub(crate) fn place_in_row(
        &mut self,
        desk: &mut Desk,
        (line, mut part, row): (usize, usize, usize),
        mut x: f32,
    ) -> Caret {
        self.load(desk.inner, line);
        if !self.look.wrap {
            part = 0;
            let count = self.lines.get(line).parts.len();
            if count > 1 {
                self.shape(desk, line, part);
            }
            while part + 1 < count && x >= self.lines.get(line).parts[part].width {
                x -= self.lines.get(line).parts[part].width;
                part += 1;
                if x < self.lines.get(line).parts[part].width * 2.0 {
                    self.shape(desk, line, part);
                }
            }
        }
        self.shape(desk, line, part);
        let here = &self.lines.get(line).parts[part];
        let shown = self.shown(line, part);
        let FlowPlace { at, ends_row } = shown.flow.place_at(row.min(here.rows - 1), x);
        let own = shown.swaps.to_own(at).min(here.range.len());
        Caret {
            ends_row,
            ..Caret::at(desk.inner.text.line_start(line) + here.range.start + own)
        }
    }

    /// A selection in every line between two places, from the column of one to that of the other.
    pub(crate) fn columns_between(
        &self,
        inner: &Inner,
        [from, to]: [(usize, usize); 2],
    ) -> Vec<Caret> {
        let tab = self.tab(inner);
        let lines = from.0.min(to.0)..=from.0.max(to.0);
        lines
            .map(|line| {
                let [anchor, head] =
                    [from.1, to.1].map(|column| inner.text.at_column(line, column, tab));
                Caret::new(anchor, head)
            })
            .collect()
    }
}
