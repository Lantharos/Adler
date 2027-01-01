use std::collections::HashSet;

use bytemuck::{Pod, Zeroable};

use crate::{Canvas, Image, Region, ScreenBuffer, Side};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlassMaterial {
    #[default]
    Luca,
    Maris,
    Rina,
}

impl GlassMaterial {
    pub(crate) fn tint(self) -> f32 {
        match self {
            Self::Luca => 1.0,
            Self::Maris => 0.0,
            Self::Rina => 0.35,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlassDrop {
    pub side: Side,
    pub center: i32,
    pub tip: Option<i32>,
    pub width: i32,
    pub depth: i32,
    pub progress: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassScheme {
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassArea {
    pub rect: [i32; 4],
    pub radius: i32,
    pub shade: Option<f32>,
    pub scheme: Option<GlassScheme>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LensArea {
    pub rect: [i32; 4],
    pub radius: i32,
    pub clip: [i32; 4],
    pub strength: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewArea {
    pub toplevel: u32,
    pub rect: [i32; 4],
    pub clip: Option<[i32; 4]>,
    pub opacity: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct PopupJoin {
    pub base: [f32; 4],
    pub bridge: [f32; 4],
    pub landing: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Quad {
    pub rect: [f32; 4],
    pub color: [f32; 4],
    pub border_color: [f32; 4],
    pub shape: [f32; 4],
}

/// A piece of a line that is one height at its left, another at its right, and bends between them.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Curve {
    pub rect: [f32; 4],
    /// At the left, towards the middle and at the right, from the top of `rect`, then half the line's width.
    pub heights: [f32; 4],
    pub color: [f32; 4],
    pub shape: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GlyphQuad {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    pub color: [f32; 4],
    pub turn: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ImageQuad {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    pub shape: [f32; 4],
    pub tint: [f32; 4],
    pub shadow: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Rounding {
    pub fade: [f32; 4],
    pub cutout: [f32; 4],
    pub rect: [f32; 4],
    pub shape: [f32; 4],
}

impl Rounding {
    pub const NONE: Self = Self {
        fade: [0.0; 4],
        cutout: [0.0; 4],
        rect: [0.0; 4],
        shape: [0.0; 4],
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchKind {
    Quads,
    Glyphs,
    Curves,
    Image(u64),
}

#[derive(Clone, Copy, Debug)]
pub struct Batch {
    pub kind: BatchKind,
    pub start: u32,
    pub count: u32,
    pub clip: Region,
    pub rounding: Rounding,
}

pub struct DisplayList {
    pub quads: Vec<Quad>,
    pub glyphs: Vec<GlyphQuad>,
    pub images: Vec<ImageQuad>,
    pub curves: Vec<Curve>,
    pub textures: Vec<Image>,
    pub canvases: Vec<Canvas>,
    pub screens: Vec<ScreenBuffer>,
    pub batches: Vec<Batch>,
    pub damage: Vec<Region>,
    pub glass: Vec<GlassArea>,
    pub glass_opacity: f32,
    pub drop: Option<GlassDrop>,
    pub join: Option<PopupJoin>,
    pub lenses: Vec<LensArea>,
    pub previews: Vec<PreviewArea>,
    pub popup_input: Option<[i32; 4]>,
    pub(crate) clip: Region,
    pub(crate) rounding: Rounding,
    seen_textures: HashSet<u64>,
    seen_canvases: HashSet<u64>,
}

impl DisplayList {
    pub(crate) fn push_quad(&mut self, quad: Quad) {
        self.extend(BatchKind::Quads, self.quads.len());
        self.quads.push(quad);
    }

    pub(crate) fn push_glyph(&mut self, glyph: GlyphQuad) {
        self.extend(BatchKind::Glyphs, self.glyphs.len());
        self.glyphs.push(glyph);
    }

    pub(crate) fn push_curve(&mut self, curve: Curve) {
        self.extend(BatchKind::Curves, self.curves.len());
        self.curves.push(curve);
    }

    pub(crate) fn push_image(&mut self, image: &Image, quad: ImageQuad) {
        if self.seen_textures.insert(image.id) {
            self.textures.push(image.clone());
        }
        self.extend(BatchKind::Image(image.id), self.images.len());
        self.images.push(quad);
    }

    pub(crate) fn push_canvas(&mut self, canvas: &Canvas, quad: ImageQuad) {
        if self.seen_canvases.insert(canvas.id) {
            self.canvases.push(canvas.clone());
        }
        self.extend(BatchKind::Image(canvas.id), self.images.len());
        self.images.push(quad);
    }

    pub(crate) fn push_screen(&mut self, screen: &ScreenBuffer, quad: ImageQuad) {
        if !self.screens.iter().any(|seen| seen.id() == screen.id()) {
            self.screens.push(screen.clone());
        }
        self.extend(BatchKind::Image(screen.id()), self.images.len());
        self.images.push(quad);
    }

    fn extend(&mut self, kind: BatchKind, start: usize) {
        let (clip, rounding) = (self.clip, self.rounding);
        match self.batches.last_mut() {
            Some(batch)
                if batch.kind == kind && batch.clip == clip && batch.rounding == rounding =>
            {
                batch.count += 1
            }
            _ => self.batches.push(Batch {
                kind,
                start: start as u32,
                count: 1,
                clip,
                rounding,
            }),
        }
    }
}

impl Default for DisplayList {
    fn default() -> Self {
        Self {
            quads: Vec::new(),
            glyphs: Vec::new(),
            images: Vec::new(),
            curves: Vec::new(),
            textures: Vec::new(),
            canvases: Vec::new(),
            screens: Vec::new(),
            batches: Vec::new(),
            damage: Vec::new(),
            glass: Vec::new(),
            glass_opacity: 0.0,
            drop: None,
            join: None,
            lenses: Vec::new(),
            previews: Vec::new(),
            popup_input: None,
            clip: Region::EVERYWHERE,
            rounding: Rounding::NONE,
            seen_textures: HashSet::new(),
            seen_canvases: HashSet::new(),
        }
    }
}
