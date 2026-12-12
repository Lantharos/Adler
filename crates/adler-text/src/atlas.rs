use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use parley::FontData;
use swash::FontRef;
use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::{Format, Vector};

const SUBPIXEL_STEPS: f32 = 4.0;
const PADDING: u32 = 1;

#[derive(Clone, Copy, Debug)]
pub struct AtlasGlyph {
    pub u: u32,
    pub v: u32,
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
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
struct GlyphKey {
    font: u64,
    index: u32,
    coords: u64,
    glyph: u32,
    size: u32,
    subpixel: u8,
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
    glyphs: HashMap<GlyphKey, Option<AtlasGlyph>>,
    dirty: Option<DirtyRect>,
    scaler: ScaleContext,
}

impl GlyphAtlas {
    pub fn new(size: u32) -> Self {
        Self {
            size,
            pixels: vec![0; (size * size) as usize],
            shelves: Vec::new(),
            glyphs: HashMap::new(),
            dirty: None,
            scaler: ScaleContext::new(),
        }
    }

    pub fn size(&self) -> u32 {
        self.size
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn take_dirty(&mut self) -> Option<DirtyRect> {
        self.dirty.take()
    }

    pub(crate) fn glyph(
        &mut self,
        font: &FontData,
        coords: &[i16],
        glyph: u32,
        size: f32,
        offset: f32,
    ) -> Option<AtlasGlyph> {
        let subpixel = (offset * SUBPIXEL_STEPS).floor().min(SUBPIXEL_STEPS - 1.0) as u8;
        let key = GlyphKey {
            font: font.data.id(),
            index: font.index,
            coords: hash_coords(coords),
            glyph,
            size: size.to_bits(),
            subpixel,
        };
        if let Some(found) = self.glyphs.get(&key) {
            return *found;
        }
        let placed = self.rasterize(font, coords, glyph, size, subpixel);
        self.glyphs.insert(key, placed);
        placed
    }

    fn rasterize(
        &mut self,
        font: &FontData,
        coords: &[i16],
        glyph: u32,
        size: f32,
        subpixel: u8,
    ) -> Option<AtlasGlyph> {
        let font_ref = FontRef::from_index(font.data.as_ref(), font.index as usize)?;
        let mut scaler = self
            .scaler
            .builder(font_ref)
            .size(size)
            .hint(false)
            .normalized_coords(coords)
            .build();
        let image = Render::new(&[Source::Outline])
            .format(Format::Alpha)
            .offset(Vector::new(f32::from(subpixel) / SUBPIXEL_STEPS, 0.0))
            .render(&mut scaler, glyph as u16)?;
        let (width, height) = (image.placement.width, image.placement.height);
        if width == 0 || height == 0 {
            return None;
        }
        let (u, v) = self.allocate(width, height)?;
        for row in 0..height {
            let source = (row * width) as usize;
            let target = ((v + row) * self.size + u) as usize;
            self.pixels[target..target + width as usize]
                .copy_from_slice(&image.data[source..source + width as usize]);
        }
        let rect = DirtyRect {
            x: u,
            y: v,
            width,
            height,
        };
        self.dirty = Some(self.dirty.map_or(rect, |dirty| dirty.union(rect)));
        Some(AtlasGlyph {
            u,
            v,
            width,
            height,
            left: image.placement.left,
            top: image.placement.top,
        })
    }

    fn allocate(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        let padded = (width + PADDING, height + PADDING);
        let size = self.size;
        if let Some(shelf) = self
            .shelves
            .iter_mut()
            .find(|shelf| shelf.height >= padded.1 && shelf.cursor + padded.0 <= size)
        {
            let at = (shelf.cursor, shelf.y);
            shelf.cursor += padded.0;
            return Some(at);
        }
        let y = self
            .shelves
            .last()
            .map_or(0, |shelf| shelf.y + shelf.height);
        if y + padded.1 > size || padded.0 > size {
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

fn hash_coords(coords: &[i16]) -> u64 {
    let mut hasher = DefaultHasher::new();
    coords.hash(&mut hasher);
    hasher.finish()
}
