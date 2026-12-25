use std::borrow::Cow;
use std::sync::Mutex;

use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamilyName, FontWeight, GenericFamily, Layout,
    LayoutContext, LineHeight, PositionedLayoutItem, StyleProperty,
};

use crate::atlas::{Face, GlyphAtlas};
use crate::ink::{Ink, ink_of};

const ELLIPSIS: &str = "…";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

const TABULAR: &str = "\"tnum\" on";
const PLAIN_CODE: &str = "\"calt\" off, \"liga\" off";
const TABULAR_CODE: &str = "\"tnum\" on, \"calt\" off, \"liga\" off";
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
    pub truncate: bool,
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
            truncate: false,
            tracking: 0.0,
            line_height: None,
            tabular: false,
            family: FontFamily::Sans,
        }
    }
}

pub struct TextSystem {
    fonts: FontContext,
    layouts: LayoutContext<()>,
}

impl Default for TextSystem {
    fn default() -> Self {
        Self {
            fonts: FontContext::new(),
            layouts: LayoutContext::new(),
        }
    }
}

impl TextSystem {
    pub fn layout(&mut self, text: &str, style: TextStyle) -> TextLayout {
        let layout = self.shape(text, style);
        let unconstrained_width = layout.width();
        TextLayout {
            layout,
            ellipsis: style.truncate.then(|| self.shape(ELLIPSIS, style)),
            max_width: None,
            aligned_in: unconstrained_width,
            unconstrained_width,
            align: style.align,
        }
    }

    fn shape(&mut self, text: &str, style: TextStyle) -> Layout<()> {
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
        builder.push_default(StyleProperty::FontSize(style.size));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(style.weight)));
        builder.push_default(StyleProperty::LetterSpacing(style.tracking * style.size));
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
    pub x: f32,
    pub y: f32,
    pub glyph: crate::Rasterized,
}

pub struct TextLayout {
    layout: Layout<()>,
    ellipsis: Option<Layout<()>>,
    max_width: Option<f32>,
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

    fn cut(&self) -> Option<(f32, &Layout<()>)> {
        let ellipsis = self.ellipsis.as_ref()?;
        let max_width = self.max_width?;
        (self.layout.width() > max_width).then(|| (max_width - ellipsis.width(), ellipsis))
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

    fn shift(&self) -> f32 {
        let Some(width) = self.max_width else {
            return 0.0;
        };
        let share = match (self.align, self.layout.is_rtl()) {
            (TextAlign::Start, false) | (TextAlign::End, true) => 0.0,
            (TextAlign::Center, _) => 0.5,
            (TextAlign::Start, true) | (TextAlign::End, false) => 1.0,
        };
        (width - self.aligned_in) * share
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
        let Some((room, ellipsis)) = self.cut() else {
            place_glyphs(
                &self.layout,
                (origin.0 + self.shift(), origin.1),
                scale,
                f32::INFINITY,
                atlas,
                &mut place,
            );
            return;
        };
        let end = place_glyphs(&self.layout, origin, scale, room, atlas, &mut place);
        place_glyphs(
            ellipsis,
            (origin.0 + end, origin.1),
            scale,
            f32::INFINITY,
            atlas,
            &mut place,
        );
    }
}

fn place_glyphs(
    layout: &Layout<()>,
    origin: (f32, f32),
    scale: f32,
    room: f32,
    atlas: &mut GlyphAtlas,
    place: &mut impl FnMut(PlacedGlyph),
) -> f32 {
    let mut end: f32 = 0.0;
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(run) = item else {
                continue;
            };
            let face = Face::new(
                run.run().font(),
                bytemuck::cast_slice(run.run().normalized_coords()),
                run.run().font_size() * scale,
            );
            for glyph in run.positioned_glyphs() {
                if glyph.x + glyph.advance > room {
                    return end;
                }
                end = end.max(glyph.x + glyph.advance);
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
                    x: column + left,
                    y: y - top,
                    glyph: rasterized,
                });
            }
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

    #[test]
    fn text_that_wrapped_before_is_aligned_in_its_wider_box() {
        assert_eq!(
            left_edge(TextAlign::End, &[20.0, 200.0, 400.0]),
            left_edge(TextAlign::End, &[400.0])
        );
    }
}
