use crate::span::Within;
use parley::{Layout, PositionedLayoutItem};
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ink {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

struct Bounds {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Bounds {
    const EMPTY: Self = Self {
        left: f32::INFINITY,
        top: f32::INFINITY,
        right: f32::NEG_INFINITY,
        bottom: f32::NEG_INFINITY,
    };

    fn add(&mut self, x: f32, y: f32) {
        self.left = self.left.min(x);
        self.right = self.right.max(x);
        self.top = self.top.min(y);
        self.bottom = self.bottom.max(y);
    }
}

struct Pen<'a> {
    bounds: &'a mut Bounds,
    origin: (f32, f32),
}

impl Pen<'_> {
    fn point(&mut self, x: f32, y: f32) {
        self.bounds.add(self.origin.0 + x, self.origin.1 - y);
    }
}

impl OutlinePen for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.point(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.point(x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.point(cx0, cy0);
        self.point(x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.point(cx0, cy0);
        self.point(cx1, cy1);
        self.point(x, y);
    }

    fn close(&mut self) {}
}

pub(crate) fn ink_of(layout: &Layout<Within>) -> Ink {
    let mut bounds = Bounds::EMPTY;
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(run) = item else {
                continue;
            };
            let font = run.run().font();
            let Ok(font_ref) = FontRef::from_index(font.data.data(), font.index) else {
                continue;
            };
            let coords: Vec<NormalizedCoord> =
                bytemuck::cast_slice::<_, i16>(run.run().normalized_coords())
                    .iter()
                    .map(|&coord| NormalizedCoord::from_bits(coord))
                    .collect();
            let size = Size::new(run.run().font_size());
            let outlines = font_ref.outline_glyphs();
            for glyph in run.positioned_glyphs() {
                if let Some(outline) = outlines.get(GlyphId::new(glyph.id)) {
                    let mut pen = Pen {
                        bounds: &mut bounds,
                        origin: (glyph.x, glyph.y),
                    };
                    let _ = outline.draw(
                        DrawSettings::unhinted(size, LocationRef::new(&coords)),
                        &mut pen,
                    );
                }
            }
        }
    }
    if bounds.left > bounds.right {
        return Ink::default();
    }
    Ink {
        x: bounds.left,
        y: bounds.top,
        width: bounds.right - bounds.left,
        height: bounds.bottom - bounds.top,
    }
}
