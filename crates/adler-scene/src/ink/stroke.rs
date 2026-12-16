use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, PathBuilder, PixmapMut, Stroke as Outline, Transform,
};

use crate::Color;

const LIGHTEST: f32 = 0.25;
const PER_PRESSURE: f32 = 1.25;
const SMOOTHING: f32 = 2.0 / 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkStyle {
    pub color: Color,
    pub width: f32,
    pub pressure: bool,
    pub opacity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
}

pub type Area = [f32; 4];

const EVERYWHERE: Area = [
    f32::NEG_INFINITY,
    f32::NEG_INFINITY,
    f32::INFINITY,
    f32::INFINITY,
];

pub(crate) const NOWHERE: Area = [
    f32::INFINITY,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::NEG_INFINITY,
];

pub(crate) fn join(a: Area, b: Area) -> Area {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn meets(a: Area, b: Area) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

struct Piece {
    start: (f32, f32),
    control: (f32, f32),
    end: (f32, f32),
    width: f32,
    reach: f32,
}

impl Piece {
    fn area(&self) -> Area {
        let xs = [self.start.0, self.control.0, self.end.0];
        let ys = [self.start.1, self.control.1, self.end.1];
        let fold = |values: [f32; 3], pick: fn(f32, f32) -> f32| {
            values.into_iter().reduce(pick).unwrap_or_default()
        };
        [
            fold(xs, f32::min) - self.reach,
            fold(ys, f32::min) - self.reach,
            fold(xs, f32::max) + self.reach,
            fold(ys, f32::max) + self.reach,
        ]
    }

    fn outline(&self, builder: &mut PathBuilder, scale: f32) {
        let (sx, sy) = self.start;
        let (cx, cy) = self.control;
        let (ex, ey) = self.end;
        let mut piece = PathBuilder::new();
        piece.move_to(sx, sy);
        piece.cubic_to(
            sx + SMOOTHING * (cx - sx),
            sy + SMOOTHING * (cy - sy),
            ex + SMOOTHING * (cx - ex),
            ey + SMOOTHING * (cy - ey),
            ex,
            ey,
        );
        let outline = Outline {
            width: self.width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Outline::default()
        };
        if let Some(stroked) = piece.finish().and_then(|path| path.stroke(&outline, scale)) {
            builder.push_path(&stroked);
        }
    }
}

#[derive(Clone, Debug)]
pub struct Stroke {
    pub style: InkStyle,
    samples: Vec<Sample>,
    area: Area,
    pub(crate) shown: bool,
}

impl Stroke {
    pub fn new(style: InkStyle) -> Self {
        Self {
            style,
            samples: Vec::new(),
            area: NOWHERE,
            shown: true,
        }
    }

    pub fn samples(&self) -> &[Sample] {
        &self.samples
    }

    pub(crate) fn area(&self) -> Area {
        self.area
    }

    fn width_at(&self, pressure: f32) -> f32 {
        if self.style.pressure {
            self.style.width * (LIGHTEST + PER_PRESSURE * pressure)
        } else {
            self.style.width
        }
    }

    pub fn add(&mut self, sample: Sample) -> Area {
        if let Some(last) = self.samples.last_mut()
            && last.x == sample.x
            && last.y == sample.y
        {
            last.pressure = last.pressure.max(sample.pressure);
            return self.tail(1);
        }
        let before = self.tail(1);
        self.samples.push(sample);
        let reach = self.width_at(sample.pressure) / 2.0;
        self.area = join(
            self.area,
            [
                sample.x - reach,
                sample.y - reach,
                sample.x + reach,
                sample.y + reach,
            ],
        );
        join(before, self.tail(2))
    }

    fn tail(&self, pieces: usize) -> Area {
        let count = self.samples.len();
        if count == 1 {
            return self.dot_area();
        }
        (count.saturating_sub(pieces).max(1)..count)
            .map(|index| self.piece(index).area())
            .fold(NOWHERE, join)
    }

    fn dot_area(&self) -> Area {
        self.samples.first().map_or(NOWHERE, |dot| {
            let reach = self.width_at(dot.pressure) / 2.0;
            [dot.x - reach, dot.y - reach, dot.x + reach, dot.y + reach]
        })
    }

    fn middle(&self, index: usize) -> (f32, f32) {
        let last = self.samples.len() - 1;
        if index == 0 || index >= last {
            let point = self.samples[index.min(last)];
            return (point.x, point.y);
        }
        let (a, b) = (self.samples[index], self.samples[index + 1]);
        ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
    }

    fn piece(&self, index: usize) -> Piece {
        let (before, here) = (self.samples[index - 1], self.samples[index]);
        let (from, to) = (self.width_at(before.pressure), self.width_at(here.pressure));
        Piece {
            start: self.middle(index - 1),
            control: (here.x, here.y),
            end: self.middle(index),
            width: (from + to) / 2.0,
            reach: from.max(to) / 2.0,
        }
    }

    pub fn touches(&self, x: f32, y: f32, radius: f32) -> bool {
        let [x1, y1, x2, y2] = self.area;
        if x < x1 - radius || x > x2 + radius || y < y1 - radius || y > y2 + radius {
            return false;
        }
        if let [dot] = self.samples[..] {
            return (x - dot.x).hypot(y - dot.y) <= radius + self.style.width / 2.0;
        }
        self.samples.windows(2).any(|pair| {
            let reach = radius + self.width_at(pair[1].pressure) / 2.0;
            distance_to_segment(x, y, pair[0], pair[1]) <= reach
        })
    }

    pub fn paint(&self, pixmap: &mut PixmapMut, transform: Transform) {
        self.paint_within(pixmap, transform, EVERYWHERE);
    }

    pub(crate) fn paint_within(&self, pixmap: &mut PixmapMut, transform: Transform, within: Area) {
        if !meets(self.area, within) {
            return;
        }
        let scale = transform.get_scale().0;
        let mut builder = PathBuilder::new();
        match self.samples[..] {
            [] => return,
            [dot] => builder.push_circle(dot.x, dot.y, self.width_at(dot.pressure) / 2.0),
            _ => {
                for index in 1..self.samples.len() {
                    let piece = self.piece(index);
                    if meets(piece.area(), within) {
                        piece.outline(&mut builder, scale);
                    }
                }
            }
        }
        let Some(path) = builder.finish() else {
            return;
        };
        let Color { r, g, b, .. } = self.style.color;
        let mut paint = Paint::default();
        paint.set_color(
            tiny_skia::Color::from_rgba(r, g, b, self.style.opacity)
                .unwrap_or(tiny_skia::Color::BLACK),
        );
        pixmap.fill_path(&path, &paint, FillRule::Winding, transform, None);
    }
}

fn distance_to_segment(x: f32, y: f32, a: Sample, b: Sample) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((x - a.x) * dx + (y - a.y) * dy) / length).clamp(0.0, 1.0)
    };
    (x - (a.x + t * dx)).hypot(y - (a.y + t * dy))
}
