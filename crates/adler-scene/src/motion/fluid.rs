use std::time::Instant;

use taffy::NodeId;

use super::{Affine, Pose, Spring};
use crate::{Align, FluidTarget, PopupPlacement, Side};

const SPREAD: Spring = Spring {
    duration: 0.225,
    bounce: 0.23,
};
const LIFT: Spring = Spring {
    duration: 0.275,
    bounce: 0.19,
};
const RETRACT: Spring = Spring {
    duration: 0.17,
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
    pub(crate) rect: [f32; 4],
    pub(crate) turn: [f32; 2],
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
        [spread, rise]: [f32; 2],
    ) -> Self {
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
        let breadth = span - (span - seed) * (1.0 - spread);
        let gap = placement.gap.max(0.0);
        let stretch = ((rise - 1.0).max(0.0) * length).min(gap * 0.5);
        let rise = rise.min(1.0);
        let depth = length * rise + stretch;
        let offset = (span - breadth) * aligned;
        let pull = (1.0 - rise) * gap * 0.82 + stretch;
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
        let radius = (radius + 9.0 * (1.0 - rise)).min(breadth.min(depth) * 0.5);
        let bridge =
            if rise > 0.0 && rise < 0.72 && gap > 0.0 && placement.shift.abs() < source.max(1.0) {
                let center = (across + (span - seed) * aligned + seed * 0.5 - placement.shift)
                    .clamp(left + seed * 0.45, left + breadth.max(seed) - seed * 0.45);
                let join = (1.0 - smooth((rise - 0.22) / 0.50)) * smooth(rise / 0.12);
                let wide = (seed * 0.68).min(86.0) * join;
                let end = if reverse {
                    along + length + gap
                } else {
                    along - gap
                };
                let distance = gap - pull + 1.0;
                let middle = end + if reverse { -distance } else { distance } * 0.5;
                let (cx, cy, turn) = if vertical {
                    (center, middle, [1.0, 0.0])
                } else {
                    (middle, center, [0.0, 1.0])
                };
                (wide > 0.5).then_some(Bridge {
                    rect: [cx - wide * 0.5, cy - distance * 0.5, wide, distance],
                    turn,
                })
            } else {
                None
            };
        let scale = rise.min(breadth / span.max(1.0)).max(0.001);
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
