//! Line, block and Powerline characters, drawn to fill their cell so that neighbours always meet.

use super::Decoration;
use tiny_skia::{FillRule, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform};

/// The weight of the arms of each box-drawing character from U+2500: up, right, down and left, where 1
/// is light, 2 is heavy and 3 is double. Those drawn another way have none.
const ARMS: &[u8] = b"\
0101020210102020000000000000000000000000000000000110021001200220\
0011001200210022110012002100220010011002200120021110121021101120\
2120221012202220101110122011102120212012102220220111011202110212\
0121012202210222110111021201120221012102220122021111111212111212\
2111112121212112221111221221221212222122222122220000000000000000\
0303303003100130033000130031003313003100330010033001300313103130\
3330101330313033031301310333130331013303131331313333000000000000\
0000000000000000000110000100001000022000020000200201102001022010";

const QUADRANTS: [u8; 10] = [4, 8, 1, 13, 9, 7, 11, 2, 6, 14];

pub(super) fn drawn(character: char) -> bool {
    matches!(character,
        '\u{2500}'..='\u{259f}' | '\u{2800}'..='\u{28ff}' | '\u{e0b0}'..='\u{e0b4}' | '\u{e0b6}'
        | '\u{e0b8}' | '\u{e0ba}' | '\u{e0bc}' | '\u{e0be}' | '\u{1fb00}'..='\u{1fb3b}')
}

/// Coverage of one cell, a byte for each pixel.
pub(super) fn draw(character: char, width: u32, height: u32, stroke: u32) -> Vec<u8> {
    let mut sprite = Sprite::new(width, height, stroke);
    let code = u32::from(character);
    match code {
        0x2504..=0x250b => sprite.dashes(code - 0x2504, if code < 0x2508 { 3 } else { 4 }),
        0x254c..=0x254f => sprite.dashes(code - 0x254c, 2),
        0x256d..=0x2570 => sprite.arc(code - 0x256d),
        0x2571..=0x2573 => sprite.diagonals(code - 0x2570),
        0x2500..=0x257f => sprite.arms(arms(code - 0x2500)),
        0x2580..=0x259f => sprite.block(code),
        0x2800..=0x28ff => sprite.braille(code - 0x2800),
        0xe0b0..=0xe0be => sprite.powerline(code),
        _ => sprite.sextant(code - 0x1fb00),
    }
    sprite.coverage()
}

fn arms(index: u32) -> [u8; 4] {
    let at = index as usize * 4;
    [0, 1, 2, 3].map(|arm| ARMS[at + arm] - b'0')
}

struct Sprite {
    pixels: Pixmap,
    width: f32,
    height: f32,
    light: f32,
}

/// The edges of the lines through the middle of a cell, along one direction.
struct Middle {
    light: [f32; 2],
    heavy: [f32; 2],
    double: [f32; 2],
}

impl Middle {
    fn of(length: f32, light: f32) -> Self {
        let start = ((length - light) * 0.5).floor();
        let heavy = ((length - light * 2.0) * 0.5).floor();
        Self {
            light: [start, start + light],
            heavy: [heavy, heavy + light * 2.0],
            double: [start - light, start + light * 2.0],
        }
    }

    /// Where an arm ends, given what it meets: the arms across it and the one it continues into.
    fn end(&self, arm: u8, across: [u8; 2], opposite: u8, far: usize) -> f32 {
        if across.contains(&2) {
            self.heavy[far]
        } else if across[0] != across[1] || arm == opposite {
            if across.contains(&3) {
                self.double[far]
            } else {
                self.light[far]
            }
        } else if across == [0, 0] {
            self.light[far]
        } else {
            self.light[1 - far]
        }
    }
}

impl Sprite {
    fn new(width: u32, height: u32, stroke: u32) -> Self {
        Self {
            pixels: Pixmap::new(width, height).expect("cells have a size"),
            width: width as f32,
            height: height as f32,
            light: stroke as f32,
        }
    }

    fn coverage(&self) -> Vec<u8> {
        let pixels = self.pixels.data().as_chunks::<4>().0;
        pixels.iter().map(|pixel| pixel[3]).collect()
    }

    fn fill(&mut self, [left, top, right, bottom]: [f32; 4]) {
        if let Some(rect) = Rect::from_ltrb(left, top, right, bottom) {
            self.pixels
                .fill_rect(rect, &Paint::default(), Transform::identity(), None);
        }
    }

    fn shape(&mut self, path: Option<Path>) {
        let paint = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        if let Some(path) = path {
            self.pixels.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    fn line(&mut self, path: Option<Path>) {
        let paint = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        let stroke = Stroke {
            width: self.light,
            ..Stroke::default()
        };
        if let Some(path) = path {
            self.pixels
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    fn arms(&mut self, [up, right, down, left]: [u8; 4]) {
        let (width, height) = (self.width, self.height);
        let rows = Middle::of(height, self.light);
        let columns = Middle::of(width, self.light);
        let meets = |other: u8, inner: f32, end: f32| if other == 3 { inner } else { end };
        for (arm, opposite, upright, near, far, inner) in [
            (up, down, true, left, right, 0),
            (right, left, false, up, down, 1),
            (down, up, true, left, right, 1),
            (left, right, false, up, down, 0),
        ] {
            let (along, across, length) = if upright {
                (&rows, &columns, height)
            } else {
                (&columns, &rows, width)
            };
            let end = along.end(arm, [near, far], opposite, 1 - inner);
            let mut stretch = |[start, stop]: [f32; 2], end: f32| {
                let [from, to] = if inner == 0 {
                    [0.0, end]
                } else {
                    [end, length]
                };
                self.fill(if upright {
                    [start, from, stop, to]
                } else {
                    [from, start, to, stop]
                });
            };
            match arm {
                0 => {}
                1 => stretch(across.light, end),
                2 => stretch(across.heavy, end),
                _ => {
                    let corner = along.light[inner];
                    stretch(
                        [across.double[0], across.light[0]],
                        meets(near, corner, end),
                    );
                    stretch([across.light[1], across.double[1]], meets(far, corner, end));
                }
            }
        }
    }

    fn dashes(&mut self, kind: u32, count: u32) {
        let upright = kind & 2 != 0;
        let (length, across) = if upright {
            (self.height, Middle::of(self.width, self.light))
        } else {
            (self.width, Middle::of(self.height, self.light))
        };
        let [start, stop] = if kind & 1 == 0 {
            across.light
        } else {
            across.heavy
        };
        let step = length / count as f32;
        let gap = (step * 0.3).max(1.0);
        for dash in 0..count {
            let from = (dash as f32 * step + gap * 0.5).round();
            let to = ((dash + 1) as f32 * step - gap * 0.5).round();
            self.fill(if upright {
                [start, from, stop, to]
            } else {
                [from, start, to, stop]
            });
        }
    }

    fn arc(&mut self, corner: u32) {
        let half = self.light * 0.5;
        let (x, y) = (
            Middle::of(self.width, self.light).light[0] + half,
            Middle::of(self.height, self.light).light[0] + half,
        );
        let (to_x, to_y) = (
            if corner == 0 || corner == 3 {
                self.width
            } else {
                0.0
            },
            if corner < 2 { self.height } else { 0.0 },
        );
        let radius = (to_x - x).abs().min((to_y - y).abs());
        let (turn_x, turn_y) = (x + radius.copysign(to_x - x), y + radius.copysign(to_y - y));
        let mut path = PathBuilder::new();
        path.move_to(x, to_y);
        path.line_to(x, turn_y);
        path.quad_to(x, y, turn_x, y);
        path.line_to(to_x, y);
        self.line(path.finish());
    }

    fn diagonals(&mut self, which: u32) {
        let (width, height) = (self.width, self.height);
        let mut path = PathBuilder::new();
        if which & 1 != 0 {
            path.move_to(width, 0.0);
            path.line_to(0.0, height);
        }
        if which & 2 != 0 {
            path.move_to(0.0, 0.0);
            path.line_to(width, height);
        }
        self.line(path.finish());
    }

    fn block(&mut self, code: u32) {
        let (width, height) = (self.width, self.height);
        let up = |eighths: u32| (height * (8 - eighths) as f32 / 8.0).round();
        let across = |eighths: u32| (width * eighths as f32 / 8.0).round();
        match code {
            0x2580 => self.fill([0.0, 0.0, width, up(4)]),
            0x2581..=0x2588 => self.fill([0.0, up(code - 0x2580), width, height]),
            0x2589..=0x258f => self.fill([0.0, 0.0, across(0x2590 - code), height]),
            0x2590 => self.fill([across(4), 0.0, width, height]),
            0x2591..=0x2593 => {
                let shade = ((code - 0x2590) * 64) as u8;
                self.pixels
                    .fill(tiny_skia::Color::from_rgba8(0, 0, 0, shade));
            }
            0x2594 => self.fill([0.0, 0.0, width, height - up(1)]),
            0x2595 => self.fill([across(7), 0.0, width, height]),
            _ => self.tiles(u32::from(QUADRANTS[code as usize - 0x2596]), 2),
        }
    }

    fn sextant(&mut self, index: u32) {
        let filled = index + 1;
        let filled = filled + u32::from(filled >= 21);
        self.tiles(filled + u32::from(filled >= 42), 3);
    }

    /// Fills parts of a cell split into two columns and some rows, a bit for each from the top left.
    fn tiles(&mut self, filled: u32, rows: u32) {
        let (width, height) = (self.width, self.height);
        let middle = (width * 0.5).round();
        let row = |index: u32| (height * index as f32 / rows as f32).round();
        for tile in (0..rows * 2).filter(|tile| filled >> tile & 1 != 0) {
            let [left, right] = if tile & 1 == 0 {
                [0.0, middle]
            } else {
                [middle, width]
            };
            self.fill([left, row(tile / 2), right, row(tile / 2 + 1)]);
        }
    }

    fn braille(&mut self, dots: u32) {
        const PLACES: [[f32; 2]; 8] = [
            [0.0, 0.0],
            [0.0, 1.0],
            [0.0, 2.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [1.0, 2.0],
            [0.0, 3.0],
            [1.0, 3.0],
        ];
        let (column, row) = (self.width / 2.0, self.height / 4.0);
        let size = (column.min(row) * 0.6).round().max(1.0);
        for (_, [x, y]) in PLACES
            .iter()
            .enumerate()
            .filter(|(dot, _)| dots >> dot & 1 != 0)
        {
            let left = ((x + 0.5) * column - size * 0.5).round();
            let top = ((y + 0.5) * row - size * 0.5).round();
            self.fill([left, top, left + size, top + size]);
        }
    }

    fn powerline(&mut self, code: u32) {
        let (width, height) = (self.width, self.height);
        let mut path = PathBuilder::new();
        let mut corners = |points: [[f32; 2]; 3], closed: bool| {
            path.move_to(points[0][0], points[0][1]);
            path.line_to(points[1][0], points[1][1]);
            path.line_to(points[2][0], points[2][1]);
            if closed {
                path.close();
            }
        };
        let (left, right) = ([0.0, width], [width, 0.0]);
        let point = |[flat, tip]: [f32; 2]| [[flat, 0.0], [tip, height * 0.5], [flat, height]];
        match code {
            0xe0b0 | 0xe0b1 => corners(point(left), code == 0xe0b0),
            0xe0b2 | 0xe0b3 => corners(point(right), code == 0xe0b2),
            0xe0b8 => corners([[0.0, 0.0], [width, height], [0.0, height]], true),
            0xe0ba => corners([[width, 0.0], [width, height], [0.0, height]], true),
            0xe0bc => corners([[0.0, 0.0], [width, 0.0], [0.0, height]], true),
            0xe0be => corners([[0.0, 0.0], [width, 0.0], [width, height]], true),
            _ => {
                let [flat, tip] = if code == 0xe0b4 { left } else { right };
                let bulge = flat + (tip - flat) * 4.0 / 3.0;
                path.move_to(flat, 0.0);
                path.cubic_to(bulge, 0.0, bulge, height, flat, height);
                path.close();
            }
        }
        let path = path.finish();
        if matches!(code, 0xe0b1 | 0xe0b3) {
            self.line(path);
        } else {
            self.shape(path);
        }
    }
}

pub(super) fn decoration_height(stroke: u32) -> u32 {
    stroke * 4
}

/// Characters a font never has to draw, to tell the masks of decorations apart.
pub(super) fn decoration_key(decoration: Decoration) -> char {
    match decoration {
        Decoration::Curly => '\u{1}',
        Decoration::Dotted => '\u{2}',
        Decoration::Dashed => '\u{3}',
    }
}

pub(super) fn decorate(decoration: Decoration, width: u32, height: u32, stroke: u32) -> Vec<u8> {
    let mut sprite = Sprite::new(width, height, stroke);
    let (width, light) = (sprite.width, sprite.light);
    match decoration {
        Decoration::Curly => {
            let middle = sprite.height * 0.5;
            let reach = middle - light * 0.5;
            let mut path = PathBuilder::new();
            path.move_to(0.0, middle);
            path.cubic_to(
                width * 0.18,
                middle - reach * 1.7,
                width * 0.32,
                middle - reach * 1.7,
                width * 0.5,
                middle,
            );
            path.cubic_to(
                width * 0.68,
                middle + reach * 1.7,
                width * 0.82,
                middle + reach * 1.7,
                width,
                middle,
            );
            sprite.line(path.finish());
        }
        Decoration::Dotted => {
            let dots = (width / (light * 2.0)).floor().max(1.0);
            let step = width / dots;
            for dot in 0..dots as u32 {
                let left = (dot as f32 * step).round();
                sprite.fill([left, 0.0, left + light, light]);
            }
        }
        Decoration::Dashed => {
            let dash = (width * 0.6).round();
            sprite.fill([0.0, 0.0, dash, light]);
        }
    }
    sprite.coverage()
}
