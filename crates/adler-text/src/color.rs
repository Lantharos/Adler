use skrifa::color::{Brush, ColorPainter, ColorStop, CompositeMode, Extend, Transform};
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::TableProvider;
use skrifa::raw::types::BoundingBox;
use skrifa::{FontRef, GlyphId, MetadataProvider};
use tiny_skia::{
    BlendMode, Color, FillRule, GradientStop, LinearGradient, Mask, Paint, Path, PathBuilder,
    Pixmap, PixmapPaint, Point, RadialGradient, Rect, Shader, SpreadMode,
};

const FOREGROUND: u16 = 0xffff;
const MAX_GLYPH_DIM: u32 = 1024;

pub(crate) fn has_color_table(data: &[u8], index: u32) -> bool {
    FontRef::from_index(data, index)
        .ok()
        .is_some_and(|font| font.colr().is_ok())
}

pub(crate) struct Painted {
    pub(crate) pixels: Vec<u8>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) left: i32,
    pub(crate) top: i32,
}

pub(crate) fn paint(
    data: &[u8],
    index: u32,
    coords: &[i16],
    glyph: u32,
    size: f32,
) -> Option<Painted> {
    if !size.is_finite() || size <= 0.0 {
        return None;
    }
    let font = FontRef::from_index(data, index).ok()?;
    let glyph_id = GlyphId::new(glyph);
    let color = font.color_glyphs().get(glyph_id)?;
    let coords: Vec<NormalizedCoord> = coords
        .iter()
        .map(|&coord| NormalizedCoord::from_bits(coord))
        .collect();
    let location = LocationRef::new(&coords);
    let bounds = color
        .bounding_box(location, Size::new(size))
        .unwrap_or_else(|| em_box(&font, location, size));
    let left = bounds.x_min.floor() as i32;
    let top = bounds.y_max.ceil() as i32;
    let right = bounds.x_max.ceil() as i32;
    let bottom = bounds.y_min.floor() as i32;
    let width = (i64::from(right) - i64::from(left)).clamp(1, i64::from(MAX_GLYPH_DIM)) as u32;
    let height = (i64::from(top) - i64::from(bottom)).clamp(1, i64::from(MAX_GLYPH_DIM)) as u32;
    let upem = font.metrics(Size::unscaled(), location).units_per_em as f32;
    if upem <= 0.0 {
        return None;
    }
    let scale = size / upem;
    let mut painter = Painter {
        font: &font,
        location,
        palette: font
            .color_palettes()
            .get(0)
            .map(|palette| {
                palette
                    .colors()
                    .iter()
                    .map(|color| Color::from_rgba8(color.red, color.green, color.blue, color.alpha))
                    .collect()
            })
            .unwrap_or_default(),
        transforms: vec![tiny_skia::Transform::from_row(
            scale,
            0.0,
            0.0,
            -scale,
            -left as f32,
            top as f32,
        )],
        clips: Vec::new(),
        layers: vec![Pixmap::new(width, height)?],
        modes: Vec::new(),
        size: (width, height),
    };
    color.paint(location, &mut painter).ok()?;
    let pixmap = painter.layers.pop()?;
    Some(Painted {
        pixels: pixmap.take(),
        width,
        height,
        left,
        top,
    })
}

fn em_box(font: &FontRef<'_>, location: LocationRef<'_>, size: f32) -> BoundingBox<f32> {
    let metrics = font.metrics(Size::new(size), location);
    BoundingBox {
        x_min: 0.0,
        y_min: metrics.descent,
        x_max: size,
        y_max: metrics.ascent,
    }
}

struct Painter<'a> {
    font: &'a FontRef<'a>,
    location: LocationRef<'a>,
    palette: Vec<Color>,
    transforms: Vec<tiny_skia::Transform>,
    clips: Vec<Option<Mask>>,
    layers: Vec<Pixmap>,
    modes: Vec<CompositeMode>,
    size: (u32, u32),
}

impl Painter<'_> {
    fn transform(&self) -> tiny_skia::Transform {
        *self.transforms.last().expect("the base transform stays")
    }

    fn clip(&self) -> Option<&Mask> {
        self.clips.last().and_then(Option::as_ref)
    }

    fn color(&self, palette_index: u16, alpha: f32) -> Color {
        let mut color = if palette_index == FOREGROUND {
            Color::BLACK
        } else {
            self.palette
                .get(usize::from(palette_index))
                .copied()
                .unwrap_or(Color::BLACK)
        };
        color.apply_opacity(alpha);
        color
    }

    fn stops(&self, stops: &[ColorStop]) -> Vec<GradientStop> {
        stops
            .iter()
            .map(|stop| GradientStop::new(stop.offset, self.color(stop.palette_index, stop.alpha)))
            .collect()
    }

    fn push_clip_path(&mut self, path: Option<Path>) {
        let mask = path.and_then(|path| {
            let mut mask = match self.clip() {
                Some(clip) => clip.clone(),
                None => {
                    let mut full = Mask::new(self.size.0, self.size.1)?;
                    full.fill_path(
                        &full_rect(self.size)?,
                        FillRule::Winding,
                        false,
                        tiny_skia::Transform::identity(),
                    );
                    full
                }
            };
            mask.intersect_path(&path, FillRule::Winding, true, self.transform());
            Some(mask)
        });
        self.clips.push(mask);
    }
}

impl ColorPainter for Painter<'_> {
    fn push_transform(&mut self, transform: Transform) {
        let next = tiny_skia::Transform::from_row(
            transform.xx,
            transform.yx,
            transform.xy,
            transform.yy,
            transform.dx,
            transform.dy,
        );
        self.transforms.push(self.transform().pre_concat(next));
    }

    fn pop_transform(&mut self) {
        if self.transforms.len() > 1 {
            self.transforms.pop();
        }
    }

    fn push_clip_glyph(&mut self, glyph_id: GlyphId) {
        let mut pen = Pen(PathBuilder::new());
        let drawn = self
            .font
            .outline_glyphs()
            .get(glyph_id)
            .and_then(|outline| {
                outline
                    .draw(
                        DrawSettings::unhinted(Size::unscaled(), self.location),
                        &mut pen,
                    )
                    .ok()
            });
        self.push_clip_path(drawn.and_then(|_| pen.0.finish()));
    }

    fn push_clip_box(&mut self, clip_box: BoundingBox<f32>) {
        let rect = Rect::from_ltrb(
            clip_box.x_min,
            clip_box.y_min,
            clip_box.x_max,
            clip_box.y_max,
        );
        self.push_clip_path(rect.map(PathBuilder::from_rect));
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let shader = match brush {
            Brush::Solid {
                palette_index,
                alpha,
            } => Some(Shader::SolidColor(self.color(palette_index, alpha))),
            Brush::LinearGradient {
                p0,
                p1,
                color_stops,
                extend,
            } => LinearGradient::new(
                Point::from_xy(p0.x, p0.y),
                Point::from_xy(p1.x, p1.y),
                self.stops(color_stops),
                spread(extend),
                self.transform(),
            ),
            Brush::RadialGradient {
                c0,
                r0,
                c1,
                r1,
                color_stops,
                extend,
            } => RadialGradient::new(
                Point::from_xy(c0.x, c0.y),
                r0.max(0.0),
                Point::from_xy(c1.x, c1.y),
                r1.max(0.0),
                self.stops(color_stops),
                spread(extend),
                self.transform(),
            ),
            Brush::SweepGradient { color_stops, .. } => color_stops
                .first()
                .map(|stop| Shader::SolidColor(self.color(stop.palette_index, stop.alpha))),
        };
        let (Some(shader), Some(rect)) = (shader, full_rect(self.size)) else {
            return;
        };
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Paint::default()
        };
        let clip = self.clips.last().and_then(Option::as_ref);
        let layer = self.layers.last_mut().expect("the base layer stays");
        layer.fill_path(
            &rect,
            &paint,
            FillRule::Winding,
            tiny_skia::Transform::identity(),
            clip,
        );
    }

    fn push_layer(&mut self, composite_mode: CompositeMode) {
        if let Some(layer) = Pixmap::new(self.size.0, self.size.1) {
            self.layers.push(layer);
            self.modes.push(composite_mode);
        }
    }

    fn pop_layer(&mut self) {
        let (Some(layer), Some(mode)) = (self.layers.pop(), self.modes.pop()) else {
            return;
        };
        let below = self.layers.last_mut().expect("the base layer stays");
        let paint = PixmapPaint {
            blend_mode: blend(mode),
            ..PixmapPaint::default()
        };
        below.draw_pixmap(
            0,
            0,
            layer.as_ref(),
            &paint,
            tiny_skia::Transform::identity(),
            None,
        );
    }
}

fn full_rect((width, height): (u32, u32)) -> Option<Path> {
    Rect::from_xywh(0.0, 0.0, width as f32, height as f32).map(PathBuilder::from_rect)
}

fn spread(extend: Extend) -> SpreadMode {
    match extend {
        Extend::Repeat => SpreadMode::Repeat,
        Extend::Reflect => SpreadMode::Reflect,
        _ => SpreadMode::Pad,
    }
}

fn blend(mode: CompositeMode) -> BlendMode {
    match mode {
        CompositeMode::Clear => BlendMode::Clear,
        CompositeMode::Src => BlendMode::Source,
        CompositeMode::Dest => BlendMode::Destination,
        CompositeMode::DestOver => BlendMode::DestinationOver,
        CompositeMode::SrcIn => BlendMode::SourceIn,
        CompositeMode::DestIn => BlendMode::DestinationIn,
        CompositeMode::SrcOut => BlendMode::SourceOut,
        CompositeMode::DestOut => BlendMode::DestinationOut,
        CompositeMode::SrcAtop => BlendMode::SourceAtop,
        CompositeMode::DestAtop => BlendMode::DestinationAtop,
        CompositeMode::Xor => BlendMode::Xor,
        CompositeMode::Plus => BlendMode::Plus,
        CompositeMode::Screen => BlendMode::Screen,
        CompositeMode::Overlay => BlendMode::Overlay,
        CompositeMode::Darken => BlendMode::Darken,
        CompositeMode::Lighten => BlendMode::Lighten,
        CompositeMode::ColorDodge => BlendMode::ColorDodge,
        CompositeMode::ColorBurn => BlendMode::ColorBurn,
        CompositeMode::HardLight => BlendMode::HardLight,
        CompositeMode::SoftLight => BlendMode::SoftLight,
        CompositeMode::Difference => BlendMode::Difference,
        CompositeMode::Exclusion => BlendMode::Exclusion,
        CompositeMode::Multiply => BlendMode::Multiply,
        CompositeMode::HslHue => BlendMode::Hue,
        CompositeMode::HslSaturation => BlendMode::Saturation,
        CompositeMode::HslColor => BlendMode::Color,
        CompositeMode::HslLuminosity => BlendMode::Luminosity,
        _ => BlendMode::SourceOver,
    }
}

struct Pen(PathBuilder);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.quad_to(cx0, cy0, x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.cubic_to(cx0, cy0, cx1, cy1, x, y);
    }

    fn close(&mut self) {
        self.0.close();
    }
}
