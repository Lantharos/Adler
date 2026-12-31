use adler_text::{CellFont, CellGlyph, CellMetrics, GlyphAtlas, Rasterized, TextSystem};

use super::{GridCell, GridLine, GridRow};
use crate::{GlyphQuad, Image, ImageQuad, Quad};

const UPRIGHT: [f32; 2] = [1.0, 0.0];

/// A row of a grid, with what it takes to draw it. Everything is placed from the grid's corner.
#[derive(Default)]
pub(super) struct Row {
    content: GridRow,
    glyphs: Option<Vec<(u16, CellGlyph)>>,
    placed_in: Option<u64>,
    pub(super) backgrounds: Vec<Quad>,
    /// The column each letter is in, and the letter.
    pub(super) letters: Vec<(u16, GlyphQuad)>,
    pub(super) lines: Vec<Quad>,
    pub(super) pictures: Vec<(Image, ImageQuad)>,
}

impl Row {
    /// Takes new content, and says whether anything changed.
    pub(super) fn set(&mut self, content: GridRow) -> bool {
        let changed = self.content != content;
        if changed {
            self.content = content;
            self.forget();
        }
        changed
    }

    pub(super) fn forget(&mut self) {
        self.glyphs = None;
        self.placed_in = None;
    }

    pub(super) fn shape(&mut self, font: &mut CellFont, system: &mut TextSystem) {
        if self.glyphs.is_some() {
            return;
        }
        let mut glyphs = Vec::with_capacity(self.content.cells.len());
        let mut start = 0;
        for (column, cell) in self.content.cells.iter().enumerate() {
            let end = start + usize::from(cell.bytes);
            let text = &self.content.text[start..end];
            start = end;
            if text.is_empty() || text == " " {
                continue;
            }
            let room = if cell.cells == 1 && is_icon(text) && self.empty_after(column) {
                2
            } else {
                cell.cells.max(1)
            };
            glyphs.push((column as u16, font.find(system, text, cell.look, room)));
        }
        self.glyphs = Some(glyphs);
    }

    fn empty_after(&self, column: usize) -> bool {
        self.content
            .cells
            .get(column + 1)
            .is_some_and(|next| next.bytes == 0 && next.cells == 1)
    }

    pub(super) fn place(&mut self, index: usize, font: &mut CellFont, atlas: &mut GlyphAtlas) {
        let epoch = atlas.epoch();
        if self.placed_in == Some(epoch) {
            return;
        }
        let Some(glyphs) = &self.glyphs else {
            return;
        };
        self.placed_in = Some(epoch);
        self.letters.clear();
        self.pictures.clear();
        let metrics = font.metrics();
        let top = (index as u32 * metrics.height) as f32;
        self.backgrounds = backgrounds(&self.content.cells, metrics, top);
        self.lines = straight_lines(&self.content.cells, metrics, top);
        for &(column, glyph) in glyphs {
            let left = (u32::from(column) * metrics.width) as f32;
            let color = opaque(self.content.cells[usize::from(column)].color);
            for part in font.parts(glyph, atlas) {
                let [x, y, width, height] = part.rect;
                let rect = [left + x, top + y, width, height];
                match &part.glyph {
                    Rasterized::Mask(mask) => self.letters.push((
                        column,
                        letter(rect, [mask.u, mask.v, mask.width, mask.height], color),
                    )),
                    Rasterized::Color(picture) => self.pictures.push((
                        Image {
                            id: picture.id,
                            width: picture.width,
                            height: picture.height,
                            pixels: picture.pixels.clone(),
                        },
                        ImageQuad {
                            rect,
                            uv: [0.0, 0.0, 1.0, 1.0],
                            shape: [0.0, 1.0, UPRIGHT[0], UPRIGHT[1]],
                            tint: [-1.0; 4],
                            shadow: [0.0; 4],
                        },
                    )),
                }
            }
        }
        for (column, cell) in self.content.cells.iter().enumerate() {
            let Some((GridLine::Other(decoration), color)) = cell.underline else {
                continue;
            };
            if let Some(part) = font.decoration(decoration, atlas)
                && let Rasterized::Mask(mask) = part.glyph
            {
                let left = (column as u32 * metrics.width) as f32;
                let [x, y, width, height] = part.rect;
                self.letters.push((
                    column as u16,
                    letter(
                        [left + x, top + y, width, height],
                        [mask.u, mask.v, mask.width, mask.height],
                        opaque(color),
                    ),
                ));
            }
        }
    }
}

fn letter(rect: [f32; 4], uv: [u32; 4], color: [f32; 4]) -> GlyphQuad {
    GlyphQuad {
        rect,
        uv: uv.map(|side| side as f32),
        color,
        turn: [UPRIGHT[0], UPRIGHT[1], 0.0, 0.0],
    }
}

/// Icons in a font's private characters are often drawn wider than a letter.
fn is_icon(text: &str) -> bool {
    text.starts_with(|first: char| {
        matches!(first, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}')
            && !matches!(first, '\u{e0b0}'..='\u{e0bf}')
    })
}

pub(super) fn opaque([r, g, b]: [u8; 3]) -> [f32; 4] {
    [
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        1.0,
    ]
}

pub(super) fn block(rect: [f32; 4], color: [f32; 4]) -> Quad {
    Quad {
        rect,
        color,
        border_color: [0.0; 4],
        shape: [0.0, 0.0, UPRIGHT[0], UPRIGHT[1]],
    }
}

/// Calls back with each stretch of neighbouring cells that are the same in some way.
fn stretches<Kind: PartialEq + Copy>(
    cells: &[GridCell],
    kind: impl Fn(&GridCell) -> Option<Kind>,
    mut each: impl FnMut(usize, usize, Kind),
) {
    let mut start = 0;
    for stretch in cells.chunk_by(|a, b| kind(a) == kind(b)) {
        if let Some(kind) = kind(&stretch[0]) {
            each(start, stretch.len(), kind);
        }
        start += stretch.len();
    }
}

fn backgrounds(cells: &[GridCell], metrics: CellMetrics, top: f32) -> Vec<Quad> {
    let width = metrics.width as f32;
    let mut quads = Vec::new();
    stretches(
        cells,
        |cell| cell.background,
        |start, count, color| {
            quads.push(block(
                [
                    start as f32 * width,
                    top,
                    count as f32 * width,
                    metrics.height as f32,
                ],
                opaque(color),
            ));
        },
    );
    quads
}

fn straight_lines(cells: &[GridCell], metrics: CellMetrics, top: f32) -> Vec<Quad> {
    let (width, stroke) = (metrics.width as f32, metrics.stroke as f32);
    let mut quads = Vec::new();
    let mut line = |start: usize, count: usize, y: f32, color| {
        quads.push(block(
            [start as f32 * width, top + y, count as f32 * width, stroke],
            opaque(color),
        ));
    };
    let lowest = metrics.height as f32 - stroke;
    stretches(
        cells,
        |cell| cell.underline,
        |start, count, (kind, color)| {
            let y = metrics.underline as f32;
            match kind {
                GridLine::Straight => line(start, count, y, color),
                GridLine::Double => {
                    line(start, count, y.min(lowest - stroke * 2.0), color);
                    line(start, count, (y + stroke * 2.0).min(lowest), color);
                }
                GridLine::Other(_) => {}
            }
        },
    );
    stretches(
        cells,
        |cell| cell.strikethrough.then_some(cell.color),
        |start, count, color| line(start, count, metrics.strikethrough as f32, color),
    );
    quads
}
