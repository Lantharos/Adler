use std::borrow::Cow;
use std::sync::{Arc, Mutex};

use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamilyName, FontStyle, FontWeight, GenericFamily,
    Layout, LayoutContext, Line, LineHeight, PositionedLayoutItem, StyleProperty,
};

use crate::atlas::{Face, GlyphAtlas};
use crate::ink::{Ink, ink_of};
use crate::span::{TextSpan, Within};

const ELLIPSIS: &str = "…";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Truncate {
    #[default]
    None,
    End,
    Middle,
}

const TABULAR: &str = "\"tnum\" on";
const PLAIN_CODE: &str = "\"calt\" off, \"liga\" off";
const TABULAR_CODE: &str = "\"tnum\" on, \"calt\" off, \"liga\" off";
const MAX_CACHED_ELLIPSES: usize = 64;
const MAX_INTERNED_FAMILIES: usize = 256;
const MAX_FAMILY_NAME_LEN: usize = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FontFamily {
    #[default]
    Sans,
    Mono,
    Emoji,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub named_family: Option<&'static str>,
    pub size: f32,
    pub weight: f32,
    pub align: TextAlign,
    pub truncate: Truncate,
    pub tracking: f32,
    pub line_height: Option<f32>,
    pub tabular: bool,
    pub family: FontFamily,
}

/// The one copy of a font family name kept for the life of the process, so styles naming it stay `Copy`.
pub fn family(name: &str) -> &'static str {
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut names = NAMES
        .lock()
        .expect("no thread panics while naming a family");
    if let Some(known) = names.iter().find(|known| **known == name) {
        return known;
    }
    if names.len() >= MAX_INTERNED_FAMILIES || name.len() > MAX_FAMILY_NAME_LEN {
        return "";
    }
    let kept: &'static str = Box::leak(name.into());
    names.push(kept);
    kept
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            named_family: None,
            size: 14.0,
            weight: 400.0,
            align: TextAlign::Start,
            truncate: Truncate::None,
            tracking: 0.0,
            line_height: None,
            tabular: false,
            family: FontFamily::Sans,
        }
    }
}

pub struct TextSystem {
    scale: f32,
    fonts: FontContext,
    layouts: LayoutContext<Within>,
    ellipses: Vec<(TextStyle, Arc<Layout<Within>>)>,
}

impl Default for TextSystem {
    fn default() -> Self {
        Self {
            scale: 1.0,
            fonts: FontContext::new(),
            layouts: LayoutContext::new(),
            ellipses: Vec::new(),
        }
    }
}

impl TextSystem {
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
        self.ellipses.clear();
    }

    pub fn layout(&mut self, text: &str, style: TextStyle, spans: &[TextSpan]) -> TextLayout {
        let layout = self.shape(text, style, spans);
        let unconstrained_width = layout.width();
        TextLayout {
            layout,
            ellipsis: (style.truncate != Truncate::None).then(|| self.ellipsis(style)),
            middle: style.truncate == Truncate::Middle,
            max_width: None,
            aligned_in: unconstrained_width,
            unconstrained_width,
            align: style.align,
        }
    }

    fn ellipsis(&mut self, style: TextStyle) -> Arc<Layout<Within>> {
        if let Some((_, known)) = self.ellipses.iter().find(|(known, _)| *known == style) {
            return known.clone();
        }
        if self.ellipses.len() == MAX_CACHED_ELLIPSES {
            self.ellipses.clear();
        }
        let shaped = Arc::new(self.shape(ELLIPSIS, style, &[]));
        self.ellipses.push((style, shaped.clone()));
        shaped
    }

    pub(crate) fn scale(&self) -> f32 {
        self.scale
    }

    pub(crate) fn shape(
        &mut self,
        text: &str,
        style: TextStyle,
        spans: &[TextSpan],
    ) -> Layout<Within> {
        let size = style.size * self.scale;
        let mut builder = self
            .layouts
            .ranged_builder(&mut self.fonts, text, 1.0, true);
        let family = match style.family {
            FontFamily::Sans => GenericFamily::SansSerif,
            FontFamily::Mono => GenericFamily::Monospace,
            FontFamily::Emoji => GenericFamily::Emoji,
        };
        let generic = FontFamilyName::Generic(family);
        builder.push_default(StyleProperty::FontFamily(match style.named_family {
            Some(name) => {
                parley::FontFamily::List(Cow::Owned(vec![FontFamilyName::named(name), generic]))
            }
            None => parley::FontFamily::Single(generic),
        }));
        builder.push_default(StyleProperty::FontSize(size));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(style.weight)));
        builder.push_default(StyleProperty::LetterSpacing(style.tracking * size));
        if let Some(height) = style.line_height {
            builder.push_default(StyleProperty::LineHeight(LineHeight::MetricsRelative(
                height,
            )));
        }
        match (style.tabular, style.family == FontFamily::Mono) {
            (true, true) => {
                builder.push_default(StyleProperty::FontFeatures(TABULAR_CODE.into()));
            }
            (true, false) => {
                builder.push_default(StyleProperty::FontFeatures(TABULAR.into()));
            }
            (false, true) => {
                builder.push_default(StyleProperty::FontFeatures(PLAIN_CODE.into()));
            }
            (false, false) => {}
        }
        for (index, span) in spans.iter().enumerate() {
            let range = || span.range.clone();
            builder.push(StyleProperty::Brush(Within(index as u32 + 1)), range());
            if let Some(weight) = span.weight {
                builder.push(StyleProperty::FontWeight(FontWeight::new(weight)), range());
            }
            if span.italic {
                builder.push(StyleProperty::FontStyle(FontStyle::Italic), range());
            }
            if span.mono {
                let mono = FontFamilyName::Generic(GenericFamily::Monospace);
                builder.push(
                    StyleProperty::FontFamily(parley::FontFamily::Single(mono)),
                    range(),
                );
                builder.push(StyleProperty::FontFeatures(PLAIN_CODE.into()), range());
            }
        }
        let mut layout = builder.build(text);
        let alignment = match style.align {
            TextAlign::Start => Alignment::Start,
            TextAlign::Center => Alignment::Center,
            TextAlign::End => Alignment::End,
        };
        layout.set_alignment(alignment, AlignmentOptions::default());
        layout.break_all_lines(None);
        layout
    }
}

pub struct PlacedGlyph {
    /// The span the glyph belongs to, if any.
    pub span: Option<usize>,
    pub x: f32,
    pub y: f32,
    pub glyph: crate::Rasterized,
}

pub struct TextLayout {
    pub(crate) layout: Layout<Within>,
    ellipsis: Option<Arc<Layout<Within>>>,
    middle: bool,
    pub(crate) max_width: Option<f32>,
    aligned_in: f32,
    unconstrained_width: f32,
    align: TextAlign,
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
