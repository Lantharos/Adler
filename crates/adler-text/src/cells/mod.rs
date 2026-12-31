//! Text on a grid of equal cells, as terminals show it.

mod sprites;

use foldhash::HashMap;
use parley::{FontData, PositionedLayoutItem};

use crate::atlas::{Face, GlyphAtlas, Rasterized};
use crate::{FontFamily, TextSpan, TextStyle, TextSystem};

const BOLD: f32 = 700.0;
const LOOKS: usize = 4;
const UNKNOWN: u32 = u32::MAX;
/// How much wider than its cells a glyph may be before it is made to fit.
const SPARE: f32 = 1.05;
/// Follows a character that is both text and an emoji, like a heart, to ask for the emoji.
const AS_EMOJI: char = '\u{fe0f}';

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CellLook {
    pub bold: bool,
    pub italic: bool,
}

impl CellLook {
    fn index(self) -> usize {
        usize::from(self.bold) | usize::from(self.italic) << 1
    }
}

/// The size of a cell in pixels, and where lines go in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellMetrics {
    pub width: u32,
    pub height: u32,
    pub stroke: u32,
    pub underline: u32,
    pub strikethrough: u32,
    baseline: i32,
}

/// A character this font has placed before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellGlyph(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Decoration {
    Curly,
    Dotted,
    Dashed,
}

/// A part of a character, placed from the top left corner of its first cell.
#[derive(Clone, Debug)]
pub struct CellPart {
    pub rect: [f32; 4],
    pub glyph: Rasterized,
}

struct Shaped {
    font: FontData,
    coords: Vec<i16>,
    size: f32,
    slant: Option<f32>,
    glyphs: Vec<(u32, [f32; 2])>,
}

enum Source {
    Drawn(char),
    Shaped(Vec<Shaped>),
}

struct Kept {
    source: Source,
    cells: u32,
    parts: Option<(u64, Vec<CellPart>)>,
}

pub struct CellFont {
    style: TextStyle,
    text_scale: f32,
    scale: f32,
    metrics: CellMetrics,
    kept: Vec<Kept>,
    plain: [[u32; 128]; LOOKS],
    known: HashMap<(Box<str>, CellLook, u8), u32>,
}

impl CellFont {
    /// A font for cells of whole pixels on a screen with this scale.
    pub fn new(
        system: &mut TextSystem,
        family: Option<&'static str>,
        size: f32,
        line_height: f32,
        scale: f32,
    ) -> Self {
        let style = TextStyle {
            named_family: family,
            family: FontFamily::Mono,
            size: size * scale,
            ..TextStyle::default()
        };
        let layout = system.shape("M", style, &[]);
        let line = layout.lines().next().expect("text has a line");
        let run = line.runs().next().expect("a letter has a run");
        let metrics = *run.font_metrics();
        let natural = metrics.ascent + metrics.descent;
        let height = (natural * line_height).round().max(1.0);
        let baseline = ((height - natural) * 0.5 + metrics.ascent).round();
        let stroke = (style.size * system.scale() / 14.0).round().max(1.0);
        Self {
            style,
            text_scale: system.scale(),
            scale,
            metrics: CellMetrics {
                width: layout.width().round().max(1.0) as u32,
                height: height as u32,
                stroke: stroke as u32,
                underline: (baseline + stroke + 1.0).min(height - stroke).max(0.0) as u32,
                strikethrough: (baseline - metrics.ascent * 0.32).round().max(0.0) as u32,
                baseline: baseline as i32,
            },
            kept: Vec::new(),
            plain: [[UNKNOWN; 128]; LOOKS],
            known: HashMap::default(),
        }
    }

    /// Whether the font is still right after the text or the screen changed size.
    pub fn fits(&self, system: &TextSystem, scale: f32) -> bool {
        self.text_scale == system.scale() && self.scale == scale
    }

    pub fn metrics(&self) -> CellMetrics {
        self.metrics
    }

    /// Finds the glyphs of a character that may take up this many cells.
    pub fn find(
        &mut self,
        system: &mut TextSystem,
        character: &str,
        look: CellLook,
        cells: u8,
    ) -> CellGlyph {
        if let (&[byte @ ..128], 1) = (character.as_bytes(), cells) {
            let known = self.plain[look.index()][usize::from(byte)];
            if known != UNKNOWN {
                return CellGlyph(known);
            }
            let index = self.keep(system, character, look, 1);
            self.plain[look.index()][usize::from(byte)] = index;
            return CellGlyph(index);
        }
        let key = (character.into(), look, cells);
        if let Some(&known) = self.known.get(&key) {
            return CellGlyph(known);
        }
        let index = self.keep(system, character, look, cells);
        self.known.insert(key, index);
        CellGlyph(index)
    }

    fn keep(&mut self, system: &mut TextSystem, character: &str, look: CellLook, cells: u8) -> u32 {
        let first = character.chars().next().unwrap_or(' ');
        let source = if sprites::drawn(first) {
            Source::Drawn(first)
        } else {
            Source::Shaped(self.shape(system, character, look, f32::from(cells)))
        };
        self.kept.push(Kept {
            source,
            cells: cells.into(),
            parts: None,
        });
        self.kept.len() as u32 - 1
    }

    fn shape(
        &self,
        system: &mut TextSystem,
        character: &str,
        look: CellLook,
        cells: f32,
    ) -> Vec<Shaped> {
        let span = TextSpan {
            range: 0..character.len(),
            weight: look.bold.then_some(BOLD),
            mono: false,
            italic: look.italic,
        };
        let style = if character.contains(AS_EMOJI) {
            TextStyle {
                named_family: None,
                family: FontFamily::Emoji,
                ..self.style
            }
        } else {
            self.style
        };
        let layout = system.shape(character, style, &[span]);
        let room = cells * self.metrics.width as f32;
        let advance = layout.width();
        let shrink = if advance > room * SPARE {
            room / advance
        } else {
            1.0
        };
        let start = ((room - advance * shrink) * 0.5).max(0.0);
        let Some(line) = layout.lines().next() else {
            return Vec::new();
        };
        let baseline = line.metrics().baseline;
        line.items()
            .filter_map(|item| {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    return None;
                };
                let glyphs = run
                    .positioned_glyphs()
                    .map(|glyph| {
                        let x = start + glyph.x * shrink;
                        (glyph.id, [x, (glyph.y - baseline) * shrink])
                    })
                    .collect();
                let run = run.run();
                Some(Shaped {
                    font: run.font().clone(),
                    coords: bytemuck::cast_slice(run.normalized_coords()).to_vec(),
                    size: run.font_size() * shrink,
                    slant: run.synthesis().skew(),
                    glyphs,
                })
            })
            .collect()
    }

    /// The parts of a character, ready to be drawn from the atlas as it is now.
    pub fn parts(&mut self, glyph: CellGlyph, atlas: &mut GlyphAtlas) -> &[CellPart] {
        let metrics = self.metrics;
        let kept = &mut self.kept[glyph.0 as usize];
        let epoch = atlas.epoch();
        if !matches!(kept.parts, Some((at, _)) if at == epoch) {
            let parts = match &kept.source {
                Source::Drawn(character) => drawn_part(*character, metrics, kept.cells, atlas)
                    .into_iter()
                    .collect(),
                Source::Shaped(runs) => shaped_parts(runs, metrics, kept.cells, atlas),
            };
            kept.parts = Some((epoch, parts));
        }
        kept.parts.as_ref().map_or(&[], |(_, parts)| parts)
    }

    /// One cell of a line that isn't straight, placed from the top of the row.
    pub fn decoration(&self, decoration: Decoration, atlas: &mut GlyphAtlas) -> Option<CellPart> {
        let metrics = self.metrics;
        let height = sprites::decoration_height(metrics.stroke);
        let glyph = atlas.drawn(
            (sprites::decoration_key(decoration), metrics.stroke),
            (metrics.width, height),
            || sprites::decorate(decoration, metrics.width, height, metrics.stroke),
        )?;
        let top = metrics.underline.min(metrics.height.saturating_sub(height));
        Some(CellPart {
            rect: [0.0, top as f32, metrics.width as f32, height as f32],
            glyph,
        })
    }
}

fn drawn_part(
    character: char,
    metrics: CellMetrics,
    cells: u32,
    atlas: &mut GlyphAtlas,
) -> Option<CellPart> {
    let (width, height) = (metrics.width * cells, metrics.height);
    let glyph = atlas.drawn((character, metrics.stroke), (width, height), || {
        sprites::draw(character, width, height, metrics.stroke)
    })?;
    Some(CellPart {
        rect: [0.0, 0.0, width as f32, height as f32],
        glyph,
    })
}

fn shaped_parts(
    runs: &[Shaped],
    metrics: CellMetrics,
    cells: u32,
    atlas: &mut GlyphAtlas,
) -> Vec<CellPart> {
    let mut parts = Vec::new();
    for run in runs {
        let Some(face) = Face::new(&run.font, &run.coords, run.size, run.slant) else {
            continue;
        };
        for &(id, [x, y]) in &run.glyphs {
            let column = x.floor();
            let Some(glyph) = atlas.glyph(&face, id, x - column) else {
                continue;
            };
            let [left, top] = glyph.offset();
            let row = metrics.baseline as f32 + y.round();
            let rect = match &glyph {
                Rasterized::Mask(mask) => [
                    column + left,
                    row - top,
                    mask.width as f32,
                    mask.height as f32,
                ],
                Rasterized::Color(color) => centred(color.size, metrics, cells),
            };
            parts.push(CellPart { rect, glyph });
        }
    }
    parts
}

/// Emoji are pictures, so they sit in the middle of their cells instead of on the baseline.
fn centred([width, height]: [f32; 2], metrics: CellMetrics, cells: u32) -> [f32; 4] {
    let room = [(metrics.width * cells) as f32, metrics.height as f32];
    let shrink = (room[0] / width).min(room[1] / height).min(1.0);
    let (width, height) = (width * shrink, height * shrink);
    [
        ((room[0] - width) * 0.5).round(),
        ((room[1] - height) * 0.5).round(),
        width,
        height,
    ]
}
