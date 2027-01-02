use std::hash::BuildHasher;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use foldhash::HashMap;
use foldhash::fast::FixedState;
use parley::FontData;

use crate::color;
use swash::FontRef;
use swash::scale::image::{Content, Image};
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::zeno::{Angle, Format, Transform, Vector};

const SUBPIXEL_STEPS: f32 = 4.0;
const SIZE_STEPS: f32 = 4.0;
const PADDING: u32 = 1;
const COLOR_IDS: u64 = 1 << 63;
/// Stands for the font of masks that come from no font.
const DRAWN: u64 = u64::MAX;
const MAX_COLOR_GLYPHS: usize = 512;
const KEPT_COLOR_GLYPHS: usize = MAX_COLOR_GLYPHS * 3 / 4;
const SOURCES: [Source; 2] = [Source::ColorBitmap(StrikeWith::BestFit), Source::Outline];

static NEXT_COLOR: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug)]
pub struct AtlasGlyph {
    pub u: u32,
    pub v: u32,
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
}

#[derive(Clone, Debug)]
pub struct ColorGlyph {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub size: [f32; 2],
    pub offset: [f32; 2],
    pub pixels: Arc<[u8]>,
}

#[derive(Clone, Debug)]
pub enum Rasterized {
    Mask(AtlasGlyph),
    Color(ColorGlyph),
}

impl Rasterized {
    pub fn offset(&self) -> [f32; 2] {
        match self {
            Self::Mask(glyph) => [glyph.left as f32, glyph.top as f32],
            Self::Color(glyph) => glyph.offset,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirtyRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl DirtyRect {
    fn union(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Self {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct FaceKey {
    font: u64,
    index: u32,
    coords: u64,
    size: u32,
    slant: i8,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    face: FaceKey,
    glyph: u32,
    subpixel: u8,
}

pub(crate) struct Face<'a> {
    font: &'a FontData,
    coords: &'a [i16],
    size: f32,
    slant: Option<f32>,
    key: FaceKey,
}

impl<'a> Face<'a> {
    pub(crate) fn new(
        font: &'a FontData,
        coords: &'a [i16],
        size: f32,
        slant: Option<f32>,
    ) -> Option<Self> {
        if !size.is_finite() || size <= 0.0 {
            return None;
        }
        let quantized = (size * SIZE_STEPS).round().clamp(1.0, u32::MAX as f32) as u32;
        Some(Self {
            font,
            coords,
            size: quantized as f32 / SIZE_STEPS,
            slant,
            key: FaceKey {
                font: font.data.id(),
                index: font.index,
                coords: FixedState::default().hash_one(coords),
                size: quantized,
                slant: slant.unwrap_or_default() as i8,
            },
        })
    }
}

struct Cached {
    glyph: Option<Rasterized>,
    used: u64,
}

impl Cached {
    fn is_color(&self) -> bool {
        matches!(self.glyph, Some(Rasterized::Color(_)))
    }
}

struct Shelf {
    y: u32,
    height: u32,
    cursor: u32,
}

pub struct GlyphAtlas {
    size: u32,
    pixels: Vec<u8>,
    shelves: Vec<Shelf>,
    glyphs: HashMap<GlyphKey, Cached>,
    lookups: u64,
    has_color: HashMap<(u64, u32), bool>,
    color_glyphs: usize,
    dirty: Option<DirtyRect>,
    needs_reset: bool,
    epoch: u64,
    scaler: ScaleContext,
}

impl GlyphAtlas {
    pub fn new(size: u32) -> Self {
        let len = usize::try_from(u64::from(size) * u64::from(size)).expect("atlas fits in memory");
        Self {
            size,
            pixels: vec![0; len],
            shelves: Vec::new(),
            glyphs: HashMap::default(),
            lookups: 0,
            has_color: HashMap::default(),
            color_glyphs: 0,
            dirty: None,
            needs_reset: false,
            epoch: 0,
            scaler: ScaleContext::new(),
        }
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn dirty(&self) -> Option<DirtyRect> {
        self.dirty
    }

    pub fn take_dirty(&mut self) -> Option<DirtyRect> {
        self.dirty.take()
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn overflowed(&self) -> bool {
        self.needs_reset
    }

    pub fn maintain(&mut self) {
        if self.needs_reset {
            self.clear();
            self.dirty = Some(DirtyRect {
                x: 0,
                y: 0,
                width: self.size,
                height: self.size,
            });
        } else if self.color_glyphs > MAX_COLOR_GLYPHS {
            self.evict_color_glyphs();
        }
    }

    /// Forgets every glyph and frees their memory. What shows the atlas has to start over too.
    pub fn clear(&mut self) {
        self.pixels = vec![0; self.pixels.len()];
        self.shelves.clear();
        self.glyphs.clear();
        self.color_glyphs = 0;
        self.needs_reset = false;
        self.dirty = None;
        self.epoch += 1;
    }

    fn evict_color_glyphs(&mut self) {
        let mut used: Vec<u64> = self
            .glyphs
            .values()
            .filter(|cached| cached.is_color())
            .map(|cached| cached.used)
            .collect();
        let evicted = used.len() - KEPT_COLOR_GLYPHS;
        let oldest_kept = *used.select_nth_unstable(evicted).1;
        self.glyphs
            .retain(|_, cached| !cached.is_color() || cached.used >= oldest_kept);
        self.color_glyphs = KEPT_COLOR_GLYPHS;
    }

    pub(crate) fn glyph(&mut self, face: &Face<'_>, glyph: u32, offset: f32) -> Option<Rasterized> {
        let font = face.font;
        let has_color = *self
            .has_color
            .entry((font.data.id(), font.index))
            .or_insert_with(|| color::has_color_table(font.data.as_ref(), font.index));
        let subpixel = if has_color {
            0
        } else {
            (offset * SUBPIXEL_STEPS)
                .floor()
                .clamp(0.0, SUBPIXEL_STEPS - 1.0) as u8
        };
        let key = GlyphKey {
            face: face.key,
            glyph,
            subpixel,
        };
        self.lookups += 1;
        if let Some(found) = self.glyphs.get_mut(&key) {
            found.used = self.lookups;
            return found.glyph.clone();
        }
        let placed = match self.rasterize(face, glyph, subpixel, has_color) {
            RasterizeOutcome::Placed(placed) => Some(placed),
            RasterizeOutcome::Empty => None,
            RasterizeOutcome::Full => {
                self.needs_reset = true;
                return None;
            }
        };
        let cached = Cached {
            glyph: placed.clone(),
            used: self.lookups,
        };
        self.color_glyphs += usize::from(cached.is_color());
        self.glyphs.insert(key, cached);
        placed
    }

    /// A mask drawn by the caller, kept like the glyphs of a font. The key has to say all it depends on.
    pub(crate) fn drawn(
        &mut self,
        (character, stroke): (char, u32),
        (width, height): (u32, u32),
        draw: impl FnOnce() -> Vec<u8>,
    ) -> Option<Rasterized> {
        let key = GlyphKey {
            face: FaceKey {
                font: DRAWN,
                index: stroke,
                coords: u64::from(width),
                size: height,
                slant: 0,
            },
            glyph: character.into(),
            subpixel: 0,
        };
        self.lookups += 1;
        if let Some(found) = self.glyphs.get_mut(&key) {
            found.used = self.lookups;
            return found.glyph.clone();
        }
        let Some(glyph) = self.keep(&draw(), (width, height), (0, 0)) else {
            self.needs_reset = true;
            return None;
        };
        let glyph = Some(Rasterized::Mask(glyph));
        self.glyphs.insert(
            key,
            Cached {
                glyph: glyph.clone(),
                used: self.lookups,
            },
        );
        glyph
    }

    fn rasterize(
        &mut self,
        face: &Face<'_>,
        glyph: u32,
        subpixel: u8,
        has_color: bool,
    ) -> RasterizeOutcome {
        let &Face {
            font,
            coords,
            size,
            slant,
            ..
        } = face;
        if has_color
            && let Some(painted) = color::paint(font.data.as_ref(), font.index, coords, glyph, size)
        {
            return RasterizeOutcome::Placed(Rasterized::Color(painted_glyph(painted)));
        }
        let Some(font_ref) = FontRef::from_index(font.data.as_ref(), font.index as usize) else {
            return RasterizeOutcome::Empty;
        };
        let mut scaler = self
            .scaler
            .builder(font_ref)
            .size(size)
            .hint(false)
            .normalized_coords(coords)
            .build();
        let Some(image) = Render::new(&SOURCES)
            .format(Format::Alpha)
            .offset(Vector::new(f32::from(subpixel) / SUBPIXEL_STEPS, 0.0))
            .transform(slant.map(|degrees| {
                Transform::skew(Angle::from_degrees(degrees), Angle::from_degrees(0.0))
            }))
            .render(&mut scaler, glyph as u16)
        else {
            return RasterizeOutcome::Empty;
        };
        let (width, height) = (image.placement.width, image.placement.height);
        if width == 0 || height == 0 {
            return RasterizeOutcome::Empty;
        }
        if image.content == Content::Color {
            let scale = size / strike_size(&font_ref, size);
            return RasterizeOutcome::Placed(Rasterized::Color(color_glyph(image, scale)));
        }
        match self.keep(
            &image.data,
            (width, height),
            (image.placement.left, image.placement.top),
        ) {
            Some(glyph) => RasterizeOutcome::Placed(Rasterized::Mask(glyph)),
            None => RasterizeOutcome::Full,
        }
    }

    fn keep(
        &mut self,
        mask: &[u8],
        (width, height): (u32, u32),
        (left, top): (i32, i32),
    ) -> Option<AtlasGlyph> {
        let (u, v) = self.allocate(width, height)?;
        for row in 0..height {
            let source = (row * width) as usize;
            let target = ((v + row) * self.size + u) as usize;
            self.pixels[target..target + width as usize]
                .copy_from_slice(&mask[source..source + width as usize]);
        }
        let x = u.saturating_sub(PADDING);
        let y = v.saturating_sub(PADDING);
        let rect = DirtyRect {
            x,
            y,
            width: u + width + PADDING - x,
            height: v + height + PADDING - y,
        };
        self.dirty = Some(self.dirty.map_or(rect, |dirty| dirty.union(rect)));
        Some(AtlasGlyph {
            u,
            v,
            width,
            height,
            left,
            top,
        })
    }

    fn allocate(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        let padded = (width.checked_add(PADDING)?, height.checked_add(PADDING)?);
        let size = self.size;
        let max_shelf_height = padded.1.saturating_mul(2);
        if let Some(shelf) = self
            .shelves
            .iter_mut()
            .filter(|shelf| {
                shelf.height >= padded.1
                    && shelf.height <= max_shelf_height
                    && shelf
                        .cursor
                        .checked_add(padded.0)
                        .is_some_and(|end| end <= size)
            })
            .min_by_key(|shelf| shelf.height)
        {
            let at = (shelf.cursor, shelf.y);
            shelf.cursor += padded.0;
            return Some(at);
        }
        let y = self
            .shelves
            .last()
            .map_or(0, |shelf| shelf.y.saturating_add(shelf.height));
        if y.checked_add(padded.1).is_none_or(|end| end > size) || padded.0 > size {
            return None;
        }
        self.shelves.push(Shelf {
            y,
            height: padded.1,
            cursor: padded.0,
        });
        Some((0, y))
    }
}

enum RasterizeOutcome {
    Placed(Rasterized),
    Empty,
    Full,
}

fn strike_size(font: &FontRef<'_>, size: f32) -> f32 {
    let mut larger: Option<f32> = None;
    let mut smaller: Option<f32> = None;
    for strike in font.color_strikes() {
        let ppem = f32::from(strike.ppem());
        if ppem >= size {
            larger = Some(larger.map_or(ppem, |best| best.min(ppem)));
        } else {
            smaller = Some(smaller.map_or(ppem, |best| best.max(ppem)));
        }
    }
    larger.or(smaller).unwrap_or(size)
}

fn painted_glyph(painted: color::Painted) -> ColorGlyph {
    ColorGlyph {
        id: COLOR_IDS | NEXT_COLOR.fetch_add(1, Ordering::Relaxed),
        width: painted.width,
        height: painted.height,
        size: [painted.width as f32, painted.height as f32],
        offset: [painted.left as f32, painted.top as f32],
        pixels: painted.pixels.into(),
    }
}

fn color_glyph(image: Image, scale: f32) -> ColorGlyph {
    let mut pixels = image.data;
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    let placement = image.placement;
    ColorGlyph {
        id: COLOR_IDS | NEXT_COLOR.fetch_add(1, Ordering::Relaxed),
        width: placement.width,
        height: placement.height,
        size: [
            placement.width as f32 * scale,
            placement.height as f32 * scale,
        ],
        offset: [placement.left as f32 * scale, placement.top as f32 * scale],
        pixels: pixels.into(),
    }
}
