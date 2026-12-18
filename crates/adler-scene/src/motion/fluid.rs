use std::time::Instant;

use taffy::NodeId;

use super::{Affine, Pose, Spring};
use crate::{Align, FluidTarget, GlassDrop, PopupPlacement, Side};

const SPREAD: Spring = Spring {
    duration: 0.405,
    bounce: 0.23,
};
const LIFT: Spring = Spring {
    duration: 0.455,
    bounce: 0.19,
};
const RETRACT: Spring = Spring {
    duration: 0.255,
    bounce: 0.16,
};

struct Flight {
    started: Instant,
    start: [f32; 2],
    velocity: [f32; 2],
}

#[derive(Default)]
pub(crate) struct Fluid {
    target: bool,
    returning: bool,
    flight: Option<Flight>,
    tracking: Option<(Instant, f32, f32)>,
    pub(crate) shown: Option<DropFrame>,
}

#[derive(Clone, Copy)]
pub(crate) struct DropFrame {
    pub(crate) holder: NodeId,
    pub(crate) rect: [f32; 4],
    pub(crate) radius: f32,
    pub(crate) content: Affine,
    pub(crate) opacity: f32,
    pub(crate) bridge: Option<Bridge>,
}

#[derive(Clone, Copy)]
pub(crate) struct Bridge {
    side: Side,
    center: f32,
    width: f32,
    end: f32,
    overlap: f32,
    pub(crate) progress: f32,
}

impl Bridge {
    pub(crate) fn drop_area(self, rect: [f32; 4]) -> GlassDrop {
        let [x, y, w, h] = rect.map(|p| p.round() as i32);
        let end = self.end.round() as i32;
        let depth = match self.side {
            Side::Top => y - end,
            Side::Right => end - (x + w),
            Side::Bottom => end - (y + h),
            Side::Left => x - end,
        };
        GlassDrop {
            side: self.side,
            center: self.center.round() as i32,
            width: self.width.round() as i32,
            depth: depth + self.overlap as i32,
            progress: (self.progress * 1000.0).round() as i32,
        }
    }

    pub(crate) fn quad(self, [x, y, w, h]: [f32; 4]) -> ([f32; 4], [f32; 2]) {
        let (depth, turn) = match self.side {
            Side::Top => (y - self.end, [-1.0, 0.0]),
            Side::Right => (self.end - (x + w), [0.0, -1.0]),
            Side::Bottom => (self.end - (y + h), [1.0, 0.0]),
            Side::Left => (x - self.end, [0.0, 1.0]),
        };
        let length = depth + 2.0;
        let (cx, cy) = if turn[0] != 0.0 {
            (self.center, self.end - turn[0] * length * 0.5)
        } else {
            (self.end + turn[1] * length * 0.5, self.center)
        };
        (
            [cx - self.width * 0.5, cy - length * 0.5, self.width, length],
            turn,
        )
    }

    pub(crate) fn tint(self) -> f32 {
        smooth((self.progress.abs() - 0.65) / 0.25)
    }
}

impl Fluid {
    pub(crate) fn moving(&self) -> bool {
        self.flight.is_some()
    }

    fn state(&self, now: Instant) -> ([f32; 2], [f32; 2]) {
        let end = f32::from(self.target);
        let Some(flight) = &self.flight else {
            return ([end; 2], [0.0; 2]);
        };
        let time = now.duration_since(flight.started).as_secs_f32();
        let axis = |i: usize, open: Spring| {
            let spring = if self.target { open } else { RETRACT };
            spring.state(flight.start[i] - end, flight.velocity[i], time)
        };
        let (span, a) = axis(0, SPREAD);
        let (rise, b) = axis(1, LIFT);
        ([end + span, end + rise], [a, b])
    }

    pub(crate) fn progress(&mut self, target: FluidTarget, instant: bool) -> [f32; 2] {
        let [spread, rise] = self.advance(target, instant);
        if rise >= 0.9 {
            self.returning = true;
        } else if rise <= 0.0 {
            self.returning = false;
        }
        [spread, if self.returning { -rise } else { rise }]
    }

    fn advance(&mut self, target: FluidTarget, instant: bool) -> [f32; 2] {
        let now = Instant::now();
        if let FluidTarget::Track(value) = target {
            let value = value.clamp(0.0, 1.0);
            let velocity = self.tracking.map_or(0.0, |(last, position, _)| {
                ((value - position) / now.duration_since(last).as_secs_f32().max(0.008))
                    .clamp(-5.0, 5.0)
            });
            self.tracking = Some((now, value, velocity));
            self.flight = None;
            return [value; 2];
        }
        let open = target == FluidTarget::Open;
        let end = f32::from(open);
        let handoff = self.tracking.take();
        if instant {
            self.flight = None;
            self.target = open;
            return [end; 2];
        }
        let (start, velocity) = if let Some((last, position, speed)) = handoff {
            let speed = if now.duration_since(last).as_millis() <= 80 {
                speed
            } else {
                0.0
            };
            ([position; 2], [speed; 2])
        } else {
            self.state(now)
        };
        if open != self.target || handoff.is_some() {
            self.flight = Some(Flight {
                started: now,
                start,
                velocity,
            });
            self.target = open;
        }
        let settled = if open {
            start[0] >= 0.9995 && (1.0 - start[1]).abs() < 0.0005 && velocity[1].abs() < 0.025
        } else {
            start.iter().all(|&p| p <= 0.001)
        };
        if settled {
            self.flight = None;
            return [end; 2];
        }
        [start[0].clamp(0.0, 1.0), start[1].max(0.0)]
    }
}

fn smooth(progress: f32) -> f32 {
    let t = progress.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl DropFrame {
    pub(crate) fn new(
        holder: NodeId,
        placement: PopupPlacement,
        anchor: [f32; 4],
        rect: [f32; 4],
        radius: f32,
        [spread, progress]: [f32; 2],
    ) -> Self {
        let rise = progress.abs();
        let vertical = matches!(placement.side, Side::Top | Side::Bottom);
        let reverse = matches!(placement.side, Side::Top | Side::Left);
        let [x, y, width, height] = rect;
        let (across, along, span, length, source) = if vertical {
            (x, y, width, height, anchor[2])
        } else {
            (y, x, height, width, anchor[3])
        };
        let aligned = match placement.align {
            Align::Start => 0.0,
            Align::Center => 0.5,
            Align::End => 1.0,
        };
        let seed = source.clamp(44.0, 148.0).min(span * 0.72);
        let bud = seed * (0.14 + 0.86 * smooth(rise / 0.54));
        let spread = spread * spread * spread;
        let breadth = bud + (span - bud) * spread;
        let gap = placement.gap.max(0.0);
        let stretch = ((rise - 1.0).max(0.0) * length).min(gap * 0.5);
        let rise = rise.min(1.0);
        let growth = rise * (0.78 + 0.22 * rise);
        let depth = length * growth + stretch;
        let center = (span - seed) * aligned + seed * 0.5;
        let offset = (center - bud * 0.5) * (1.0 - spread);
        let lift = smooth(rise / 0.52) * (1.0 - smooth((rise - 0.52) / 0.48));
        let reach = (seed * 0.45).min(gap * 6.0).min(length * 0.28);
        let travel = if progress < 0.0 {
            1.0 - 0.35 * smooth((0.9 - rise) / 0.3)
        } else {
            1.0
        };
        let pull = (1.0 - rise) * gap * 0.82 + stretch - reach * lift * travel;
        let advance = if reverse {
            length - depth + pull
        } else {
            -pull
        };
        let left = across + offset;
        let top = along + advance;
        let extent = if vertical {
            [left, top, breadth, depth]
        } else {
            [top, left, depth, breadth]
        };
        let radius = (radius + seed * 0.4 * (1.0 - smooth((rise - 0.26) / 0.68)))
            .min(breadth.min(depth) * 0.5);
        let bridge =
            if rise > 0.0 && rise < 0.9 && gap > 0.0 && placement.shift.abs() < source.max(1.0) {
                let base = seed.min(breadth);
                let center = (across + center - placement.shift)
                    .clamp(left + base * 0.45, left + breadth - base * 0.45);
                let wide = base * 0.90 * smooth(rise / 0.11);
                let end = if reverse {
                    along + length + gap
                } else {
                    along - gap
                };
                (wide > 0.5).then_some(Bridge {
                    side: match placement.side {
                        Side::Top => Side::Bottom,
                        Side::Bottom => Side::Top,
                        Side::Left => Side::Right,
                        Side::Right => Side::Left,
                    },
                    center,
                    width: wide,
                    end,
                    overlap: placement.overlap,
                    progress,
                })
            } else {
                None
            };
        let scale = growth.min(breadth / span.max(1.0)).max(0.001);
        let dx = extent[0] - x + (extent[2] - width * scale) * 0.5;
        let dy = extent[1] - y + (extent[3] - height * scale) * 0.5;
        Self {
            holder,
            rect: extent,
            radius,
            bridge,
            content: Affine::around((x, y), Pose::new(dx, dy, scale, 0.0, 1.0)),
            opacity: smooth((rise - 0.30) / 0.62),
        }
    }
}
