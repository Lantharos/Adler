use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontFamilyName, FontWeight,
    GenericFamily, Layout, LayoutContext, PositionedLayoutItem, StyleProperty,
};

use crate::atlas::GlyphAtlas;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: f32,
    pub align: TextAlign,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            size: 14.0,
            weight: 400.0,
            align: TextAlign::Start,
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
        let mut builder = self
            .layouts
            .ranged_builder(&mut self.fonts, text, 1.0, true);
        builder.push_default(StyleProperty::FontFamily(FontFamily::Single(
            FontFamilyName::Generic(GenericFamily::SansSerif),
        )));
        builder.push_default(StyleProperty::FontSize(style.size));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(style.weight)));
        let mut layout = builder.build(text);
        let alignment = match style.align {
            TextAlign::Start => Alignment::Start,
            TextAlign::Center => Alignment::Center,
            TextAlign::End => Alignment::End,
        };
        layout.set_alignment(alignment, AlignmentOptions::default());
        layout.break_all_lines(None);
        TextLayout {
            layout,
            max_width: None,
        }
    }
}

pub struct PlacedGlyph {
    pub x: f32,
    pub y: f32,
    pub glyph: crate::AtlasGlyph,
}

pub struct TextLayout {
    layout: Layout<()>,
    max_width: Option<f32>,
}

impl TextLayout {
    pub fn width(&self) -> f32 {
        self.layout.width()
    }

    pub fn height(&self) -> f32 {
        self.layout.height()
    }

    pub fn fit(&mut self, max_width: Option<f32>) {
        if self.max_width != max_width {
            self.max_width = max_width;
            self.layout.break_all_lines(max_width);
        }
    }

    pub fn glyphs(
        &self,
        origin: (f32, f32),
        scale: f32,
        atlas: &mut GlyphAtlas,
        mut place: impl FnMut(PlacedGlyph),
    ) {
        for line in self.layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let font = run.run().font();
                let size = run.run().font_size() * scale;
                let coords: &[i16] = bytemuck::cast_slice(run.run().normalized_coords());
                for glyph in run.positioned_glyphs() {
                    let x = (origin.0 + glyph.x) * scale;
                    let y = ((origin.1 + glyph.y) * scale).round();
                    let column = x.floor();
                    let Some(rasterized) = atlas.glyph(font, coords, glyph.id, size, x - column)
                    else {
                        continue;
                    };
                    place(PlacedGlyph {
                        x: column + rasterized.left as f32,
                        y: y - rasterized.top as f32,
                        glyph: rasterized,
                    });
                }
            }
        }
    }
}
