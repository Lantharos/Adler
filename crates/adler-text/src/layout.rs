use std::sync::Arc;

use parley::{Layout, Line, PositionedLayoutItem};

use crate::atlas::{Face, GlyphAtlas};
use crate::ink::{Ink, ink_of};
use crate::span::Within;
use crate::system::TextAlign;

pub struct PlacedGlyph {
    /// The span the glyph belongs to, if any.
    pub span: Option<usize>,
    pub x: f32,
    pub y: f32,
    pub glyph: crate::Rasterized,
}

pub struct TextLayout {
    pub(crate) layout: Layout<Within>,
    pub(crate) ellipsis: Option<Arc<Layout<Within>>>,
    pub(crate) middle: bool,
    pub(crate) max_width: Option<f32>,
    pub(crate) aligned_in: f32,
    pub(crate) unconstrained_width: f32,
    pub(crate) align: TextAlign,
}

impl TextLayout {
    pub fn width(&self) -> f32 {
        match self.cut() {
            Some(_) => self.max_width.unwrap_or_default(),
            None => self.layout.width(),
        }
    }

    fn cut(&self) -> Option<(f32, Line<'_, Within>)> {
        let ellipsis = self.ellipsis.as_ref()?.lines().next()?;
        let max_width = self.max_width?;
        (self.layout.width() > max_width).then_some((max_width, ellipsis))
    }

    pub fn natural_width(&self) -> f32 {
        self.unconstrained_width
    }

    pub fn height(&self) -> f32 {
        self.layout.height()
    }

    /// The box the glyphs' outlines cover, from the layout's top left corner.
    pub fn ink(&self) -> Ink {
        let ink = ink_of(&self.layout);
        Ink {
            x: ink.x + self.shift(),
            ..ink
        }
    }

    pub(crate) fn shift(&self) -> f32 {
        let Some(width) = self.max_width else {
            return 0.0;
        };
        (width - self.aligned_in) * self.share_before()
    }

    fn share_before(&self) -> f32 {
        match (self.align, self.layout.is_rtl()) {
            (TextAlign::Start, false) | (TextAlign::End, true) => 0.0,
            (TextAlign::Center, _) => 0.5,
            (TextAlign::Start, true) | (TextAlign::End, false) => 1.0,
        }
    }

    pub fn fit(&mut self, max_width: Option<f32>) {
        if self.max_width != max_width {
            let prev = self.max_width;
            self.max_width = max_width;
            if self.ellipsis.is_none() {
                let both_fit = prev.is_none_or(|width| width >= self.unconstrained_width)
                    && max_width.is_none_or(|width| width >= self.unconstrained_width);
                if !both_fit {
                    self.layout.break_all_lines(max_width);
                    self.aligned_in = max_width.unwrap_or(self.unconstrained_width);
                }
            }
        }
    }

    pub fn glyphs(
        &self,
        origin: (f32, f32),
        scale: f32,
        atlas: &mut GlyphAtlas,
        mut place: impl FnMut(PlacedGlyph),
    ) {
        let Some((max_width, ellipsis)) = self.cut() else {
            let origin = (origin.0 + self.shift(), origin.1);
            for line in self.layout.lines() {
                place_line(&line, origin, scale, Kept::All, atlas, &mut place);
            }
            return;
        };
        let (dots, rtl) = (ellipsis.metrics(), self.layout.is_rtl());
        for line in self.layout.lines() {
            let metrics = line.metrics();
            let width = metrics.advance - metrics.hanging_advance;
            let start = metrics.offset + if rtl { metrics.hanging_advance } else { 0.0 };
            let spare = max_width - width;
            if spare >= 0.0 {
                let left = origin.0 + spare * self.share_before() - start;
                place_line(&line, (left, origin.1), scale, Kept::All, atlas, &mut place);
                continue;
            }
            let room = max_width - dots.advance;
            if self.middle && room > 0.0 {
                let mut prefix = start;
                let mut suffix = start + width;
                for item in line.items() {
                    let PositionedLayoutItem::GlyphRun(run) = item else {
                        continue;
                    };
                    for glyph in run.positioned_glyphs() {
                        let end = glyph.x + glyph.advance;
                        if end <= start + room * 0.5 {
                            prefix = prefix.max(end);
                        } else if glyph.x >= width - room + prefix {
                            suffix = suffix.min(glyph.x);
                        }
                    }
                }
                let inset = (room - (prefix - start) - (start + width - suffix)).max(0.0)
                    * self.share_before();
                let x = origin.0 + inset - start;
                place_line(
                    &line,
                    (x, origin.1),
                    scale,
                    Kept::Until(prefix),
                    atlas,
                    &mut place,
                );
                place_line(
                    &ellipsis,
                    (
                        x + prefix - dots.offset,
                        origin.1 + metrics.baseline - dots.baseline,
                    ),
                    scale,
                    Kept::All,
                    atlas,
                    &mut place,
                );
                place_line(
                    &line,
                    (x + prefix + dots.advance - suffix, origin.1),
                    scale,
                    Kept::From(suffix),
                    atlas,
                    &mut place,
                );
                continue;
            }
            let (left, kept) = if rtl {
                let left = origin.0 + spare - start;
                (left, Kept::From(start + width - room))
            } else {
                (origin.0 - start, Kept::Until(start + room))
            };
            let end = left + place_line(&line, (left, origin.1), scale, kept, atlas, &mut place);
            let dots_left = if rtl { end - dots.advance } else { end };
            let dots_top = origin.1 + metrics.baseline - dots.baseline;
            place_line(
                &ellipsis,
                (dots_left - dots.offset, dots_top),
                scale,
                Kept::All,
                atlas,
                &mut place,
            );
        }
    }
}

#[derive(Clone, Copy)]
enum Kept {
    All,
    Until(f32),
    From(f32),
}

/// Places the glyphs of a line that are kept, and says where they end on the side that was cut.
fn place_line(
    line: &Line<'_, Within>,
    origin: (f32, f32),
    scale: f32,
    kept: Kept,
    atlas: &mut GlyphAtlas,
    place: &mut impl FnMut(PlacedGlyph),
) -> f32 {
    let metrics = line.metrics();
    let mut end = match kept {
        Kept::From(_) => metrics.offset + metrics.advance,
        Kept::All | Kept::Until(_) => metrics.offset,
    };
    for item in line.items() {
        let PositionedLayoutItem::GlyphRun(run) = item else {
            continue;
        };
        let face = Face::new(
            run.run().font(),
            bytemuck::cast_slice(run.run().normalized_coords()),
            run.run().font_size() * scale,
            run.run().synthesis().skew(),
        );
        let span = (run.style().brush.0 as usize).checked_sub(1);
        for glyph in run.positioned_glyphs() {
            match kept {
                Kept::All => {}
                Kept::Until(limit) if glyph.x + glyph.advance > limit => return end,
                Kept::Until(_) => end = end.max(glyph.x + glyph.advance),
                Kept::From(limit) if glyph.x < limit => continue,
                Kept::From(_) => end = end.min(glyph.x),
            }
            let x = (origin.0 + glyph.x) * scale;
            let y = ((origin.1 + glyph.y) * scale).round();
            let column = x.floor();
            let Some(rasterized) = face
                .as_ref()
                .and_then(|face| atlas.glyph(face, glyph.id, x - column))
            else {
                continue;
            };
            let [left, top] = rasterized.offset();
            place(PlacedGlyph {
                span,
                x: column + left,
                y: y - top,
                glyph: rasterized,
            });
        }
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TextStyle, TextSystem, Truncate};

    fn left_edge(align: TextAlign, widths: &[f32]) -> f32 {
        let mut layout = TextSystem::default().layout(
            "Hello there",
            TextStyle {
                align,
                ..TextStyle::default()
            },
            &[],
        );
        for &width in widths {
            layout.fit(Some(width));
        }
        layout.ink().x
    }

    #[test]
    fn text_that_fits_is_aligned_in_its_box() {
        let start = left_edge(TextAlign::Start, &[400.0]);
        let end = left_edge(TextAlign::End, &[400.0]);
        let center = left_edge(TextAlign::Center, &[400.0]);
        assert!(end > 300.0);
        assert!((center - (start + end) / 2.0).abs() < 0.5);
    }

    fn placed(text: &str, width: f32) -> Vec<(f32, f32)> {
        let mut layout = TextSystem::default().layout(
            text,
            TextStyle {
                truncate: Truncate::End,
                ..TextStyle::default()
            },
            &[],
        );
        layout.fit(Some(width));
        let mut placed = Vec::new();
        layout.glyphs((0.0, 0.0), 1.0, &mut GlyphAtlas::new(512), |glyph| {
            placed.push((glyph.x, glyph.y));
        });
        placed
    }

    #[test]
    fn every_line_is_shortened_on_its_own() {
        let long = "The second line is far too long to fit";
        let below = placed(long, 100.0).len();
        assert_eq!(placed(&format!("Hi\n{long}\nHi"), 100.0).len(), below + 4);
    }

    #[test]
    fn right_to_left_text_keeps_its_beginning() {
        let sentence = "אבגדהוזחטיכלמנסעפצקרשת";
        let start = placed(&sentence.chars().take(3).collect::<String>(), 100.0);
        let cut = placed(sentence, 100.0);
        assert!(start.iter().all(|glyph| cut.contains(glyph)));
    }

    #[test]
    fn text_that_wrapped_before_is_aligned_in_its_wider_box() {
        assert_eq!(
            left_edge(TextAlign::End, &[20.0, 200.0, 400.0]),
            left_edge(TextAlign::End, &[400.0])
        );
    }
}
