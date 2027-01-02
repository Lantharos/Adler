use std::ops::Range;

use parley::{Affinity, Cursor, Layout, Line};

use crate::atlas::{Face, GlyphAtlas, Rasterized};
use crate::span::{TextSpan, Within};
use crate::system::{TextStyle, TextSystem};

/// The measures rows of text in one style share, whatever fonts their characters come from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlowMetrics {
    pub ascent: f32,
    pub descent: f32,
    /// How wide a digit is, which in a font for code every character is.
    pub digit: f32,
}

/// A place in a flow. Where a row ends because there was no more room, `ends_row` tells the end of it
/// from the start of the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlowPlace {
    pub at: usize,
    pub ends_row: bool,
}

pub struct FlowGlyph {
    /// Where the character it stands for starts in the text.
    pub at: usize,
    /// From the left of the row, and from its baseline, in pixels of the screen.
    pub x: f32,
    pub y: f32,
    pub glyph: Rasterized,
}

/// A paragraph that someone edits, in rows. Places in it are bytes, and measures are from its left edge.
pub struct Flow(Layout<Within>);

impl TextSystem {
    pub fn flow_metrics(&mut self, style: TextStyle) -> FlowMetrics {
        let layout = self.shape("0", style, &[]);
        let line = layout.get(0).expect("a digit is on a line");
        let run = line.runs().next().expect("a digit has a font");
        let metrics = run.font_metrics();
        FlowMetrics {
            ascent: metrics.ascent,
            descent: metrics.descent,
            digit: run.advance(),
        }
    }

    /// Lays out a paragraph, in rows where it has to fit a width.
    pub fn flow(
        &mut self,
        text: &str,
        style: TextStyle,
        spans: &[TextSpan],
        width: Option<f32>,
    ) -> Flow {
        let mut layout = self.shape(text, style, spans);
        if width.is_some() {
            layout.break_all_lines(width);
        }
        Flow(layout)
    }
}

impl Flow {
    pub fn rows(&self) -> usize {
        self.0.len().max(1)
    }

    fn row(&self, row: usize) -> Option<Line<'_, Within>> {
        self.0.get(row.min(self.0.len().checked_sub(1)?))
    }

    pub fn range(&self, row: usize) -> Range<usize> {
        self.row(row).map_or(0..0, |line| line.text_range())
    }

    pub fn width(&self, row: usize) -> f32 {
        self.row(row).map_or(0.0, |line| line.metrics().advance)
    }

    /// Whether the paragraph as a whole reads from right to left.
    pub fn reads_left(&self) -> bool {
        self.0.is_rtl()
    }

    /// Whether some of it reads from right to left.
    pub fn reads_back(&self) -> bool {
        self.0.is_rtl()
            || self
                .0
                .lines()
                .any(|line| line.runs().any(|run| run.is_rtl()))
    }

    fn cursor(&self, place: FlowPlace) -> Cursor {
        let affinity = if place.ends_row {
            Affinity::Upstream
        } else {
            Affinity::Downstream
        };
        Cursor::from_byte_index(&self.0, place.at, affinity)
    }

    fn place(&self, cursor: Cursor) -> FlowPlace {
        let at = cursor.index();
        let ends = cursor.affinity() == Affinity::Upstream
            && (1..self.rows()).any(|row| self.range(row).start == at);
        FlowPlace { at, ends_row: ends }
    }

    pub fn row_of(&self, place: FlowPlace) -> usize {
        let row = (1..self.0.len())
            .take_while(|&row| self.range(row).start <= place.at)
            .last()
            .unwrap_or(0);
        if place.ends_row && row > 0 && self.range(row).start == place.at {
            row - 1
        } else {
            row
        }
    }

    /// The row a caret is in, and how far from the left it is.
    pub fn caret(&self, place: FlowPlace) -> (usize, f32) {
        let row = self.row_of(place);
        if self.0.text_len() == 0 {
            return (0, 0.0);
        }
        let x = self.cursor(place).geometry(&self.0, 0.0).x0 as f32;
        (row, x)
    }

    /// The place closest to a distance from the left.
    pub fn place_at(&self, row: usize, x: f32) -> FlowPlace {
        let Some(line) = self.row(row).filter(|_| self.0.text_len() > 0) else {
            return FlowPlace::default();
        };
        let metrics = line.metrics();
        let middle = (metrics.block_min_coord + metrics.block_max_coord) * 0.5;
        self.place(Cursor::from_point(&self.0, x, middle))
    }

    /// The character a distance from the left falls on.
    pub fn character_at(&self, row: usize, x: f32) -> Option<Range<usize>> {
        let line = self.row(row)?;
        let mut left = line.metrics().offset;
        for cluster in line.runs().flat_map(|run| run.visual_clusters()) {
            left += cluster.advance();
            if x < left {
                return Some(cluster.text_range());
            }
        }
        None
    }

    /// One character to the left or right as it looks on screen, or nothing where the text ends.
    pub fn beside(&self, place: FlowPlace, right: bool) -> Option<FlowPlace> {
        let cursor = self.cursor(place);
        let next = if right {
            cursor.next_visual(&self.0)
        } else {
            cursor.previous_visual(&self.0)
        };
        (next.index() != place.at).then(|| self.place(next))
    }

    /// The stretches a range of the text takes up in a row, as their left and right ends.
    pub fn behind(&self, row: usize, range: Range<usize>) -> Vec<[f32; 2]> {
        let Some(line) = self.row(row) else {
            return Vec::new();
        };
        let mut left = line.metrics().offset;
        let mut stretches: Vec<[f32; 2]> = Vec::new();
        for cluster in line.runs().flat_map(|run| run.visual_clusters()) {
            let right = left + cluster.advance();
            let text = cluster.text_range();
            if text.start < range.end && range.start < text.end {
                match stretches.last_mut() {
                    Some(last) if last[1] >= left - 0.01 => last[1] = right,
                    _ => stretches.push([left, right]),
                }
            }
            left = right;
        }
        stretches
    }

    /// The characters of a row from left to right, with where each starts and how wide it is.
    pub fn characters(&self, row: usize) -> Vec<(Range<usize>, [f32; 2])> {
        let Some(line) = self.row(row) else {
            return Vec::new();
        };
        let mut left = line.metrics().offset;
        line.runs()
            .flat_map(|run| run.visual_clusters())
            .map(|cluster| {
                let x = left;
                left += cluster.advance();
                (cluster.text_range(), [x, cluster.advance()])
            })
            .collect()
    }

    pub fn glyphs(
        &self,
        row: usize,
        scale: f32,
        atlas: &mut GlyphAtlas,
        mut place: impl FnMut(FlowGlyph),
    ) {
        let Some(line) = self.row(row) else {
            return;
        };
        let mut left = line.metrics().offset;
        for run in line.runs() {
            let face = Face::new(
                run.font(),
                bytemuck::cast_slice(run.normalized_coords()),
                run.font_size() * scale,
                run.synthesis().skew(),
            );
            for cluster in run.visual_clusters() {
                let mut pen = left;
                left += cluster.advance();
                let at = cluster.text_range().start;
                for glyph in cluster.glyphs() {
                    let x = (pen + glyph.x) * scale;
                    pen += glyph.advance;
                    let column = x.floor();
                    let Some(glyph) = face
                        .as_ref()
                        .and_then(|face| atlas.glyph(face, glyph.id, x - column))
                        .map(|rasterized| {
                            (rasterized.offset(), (glyph.y * scale).round(), rasterized)
                        })
                    else {
                        continue;
                    };
                    let ([left, top], y, glyph) = glyph;
                    place(FlowGlyph {
                        at,
                        x: column + left,
                        y: y - top,
                        glyph,
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow(text: &str, width: Option<f32>) -> Flow {
        TextSystem::default().flow(text, TextStyle::default(), &[], width)
    }

    fn at(at: usize) -> FlowPlace {
        FlowPlace {
            at,
            ends_row: false,
        }
    }

    #[test]
    fn glyphs_are_where_a_plain_layout_puts_them() {
        for (text, width) in [
            ("The quick brown fox, ﬁrst of all", Some(90.0)),
            ("hello שלום עולם world", None),
            ("e\u{301}t 👩‍👩‍👧 x", None),
        ] {
            let mut system = TextSystem::default();
            let mut plain = Vec::new();
            let mut layout = system.layout(text, TextStyle::default(), &[]);
            layout.fit(width);
            layout.glyphs((0.0, 0.0), 1.0, &mut GlyphAtlas::new(512), |glyph| {
                plain.push(glyph.x)
            });
            let flow = system.flow(text, TextStyle::default(), &[], width);
            let mut own = Vec::new();
            for row in 0..flow.rows() {
                flow.glyphs(row, 1.0, &mut GlyphAtlas::new(512), |glyph| {
                    own.push(glyph.x)
                });
            }
            assert_eq!(own, plain, "{text}");
        }
    }

    #[test]
    fn a_caret_is_found_again_where_it_is() {
        for (text, width) in [
            ("The quick brown fox jumps over", Some(80.0)),
            ("שלום עולם ומה שלומך היום", Some(70.0)),
            ("plain text", None),
        ] {
            let flow = flow(text, width);
            for (index, _) in text.char_indices() {
                let (row, x) = flow.caret(at(index));
                assert_eq!(flow.place_at(row, x).at, index, "{text} at {index}");
            }
        }
    }

    #[test]
    fn a_row_that_wraps_has_two_ends() {
        let flow = flow("aaaa bbbb cccc", Some(40.0));
        assert!(flow.rows() > 1);
        let start = flow.range(1).start;
        let end = FlowPlace {
            at: start,
            ends_row: true,
        };
        assert_eq!(flow.row_of(at(start)), 1);
        assert_eq!(flow.row_of(end), 0);
        assert!(flow.caret(end).1 > flow.caret(at(start)).1);
        assert_eq!(flow.place_at(0, 1000.0), end);
    }

    #[test]
    fn left_goes_left_in_hebrew_too() {
        let flow = flow("אבג", None);
        let (_, before) = flow.caret(at(2));
        let next = flow.beside(at(2), false).unwrap();
        assert!(flow.caret(next).1 < before);
        assert_eq!(next.at, 4);
    }
}
