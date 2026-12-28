use std::time::Instant;

use taffy::NodeId;

use super::{Affine, Pose, Spring};
use crate::{Align, FluidTarget, GlassDrop, PopupPlacement, Side};

const CONTENT_STRETCH: f32 = 0.45;
const CENTERED_FROM: f32 = 0.88;
const SPREAD: Spring = Spring {
    duration: 0.43,
    bounce: 0.235,
};
const LIFT: Spring = Spring {
    duration: 0.455,
    bounce: 0.27,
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
    pub(crate) origin: [f32; 2],
    pub(crate) pointer: Option<[f32; 2]>,
    /// Where the pointer last was over the popup, which a menu opened at a
    /// point closes into.
    pub(crate) hovered: Option<[f32; 2]>,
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
    /// How much of its contents show.
    pub(crate) opacity: f32,
    /// How much of all of it shows.
    pub(crate) fade: f32,
    pub(crate) bridge: Option<Bridge>,
}

#[derive(Clone, Copy)]
pub(crate) struct Bridge {
    side: Side,
    center: f32,
    tip: Option<f32>,
    width: f32,
    end: f32,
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
            tip: self.tip.map(|tip| tip.round() as i32),
            width: self.width.round() as i32,
            depth,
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
        smooth((self.progress - 0.44) / 0.44)
    }
}

impl Fluid {
    pub(crate) fn open(&self) -> bool {
        self.target
    }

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
        let was_open = self.target;
        let [spread, rise] = self.advance(target, instant);
        if was_open && !self.target {
            self.returning = rise >= 0.9;
        } else if rise <= 0.0 {
            self.returning = false;
        }
        [spread, rise]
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
            (0..2).all(|i| (start[i] - end).abs() < 0.0005 && velocity[i].abs() < 0.08)
        } else {
            start.iter().all(|&p| p <= 0.001)
        };
        if settled {
            self.flight = None;
            return [end; 2];
        }
        start.map(|value| value.max(0.0))
    }
}

fn expand(progress: f32) -> f32 {
    let t = progress.min(1.0);
    t * t * (2.0 - t)
}

fn stretch(progress: f32, distance: f32, margin: f32) -> f32 {
    if progress <= 1.0 || margin == 0.0 {
        return 0.0;
    }
    let excess = (progress - 1.0) * distance;
    excess * margin / (margin * margin + excess * excess).sqrt()
}

fn smooth(progress: f32) -> f32 {
    let t = progress.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl DropFrame {
    /// The popup shrunk by `size` around `point` and stretched by `wider` and
    /// `longer`, its corners rounding into a bead as it gets small.
    fn around(
        holder: NodeId,
        [x, y, w, h]: [f32; 4],
        radius: f32,
        [px, py]: [f32; 2],
        size: f32,
        [wider, longer]: [f32; 2],
    ) -> Self {
        let bead = 1.0 - smooth(size / 0.5);
        let side = w.min(h);
        let width = (w + (side - w) * bead) * size + wider;
        let height = (h + (side - h) * bead) * size + longer;
        let left = px - width * ((px - x) / w.max(1.0));
        let top = py - height * ((py - y) / h.max(1.0));
        let scale = (width / w.max(1.0)).min(height / h.max(1.0)).max(0.001);
        let shown = 1.0 + (scale - 1.0) * CONTENT_STRETCH.max(smooth((1.0 - scale) / 0.1));
        Self {
            holder,
            rect: [left, top, width, height],
            radius: (radius + side * 0.5 * bead).min(width.min(height) * 0.5),
            content: Affine::around(
                (x, y),
                Pose::new(
                    left - x + (width - w * shown) * 0.5,
                    top - y + (height - h * shown) * 0.5,
                    shown,
                    0.0,
                    1.0,
                ),
            ),
            opacity: smooth((scale - 0.44) / 0.41),
            fade: 1.0,
            bridge: None,
        }
    }
}

impl Fluid {
    pub(crate) fn frame(
        &self,
        holder: NodeId,
        placement: PopupPlacement,
        anchor: [f32; 4],
        rect: [f32; 4],
        radius: f32,
        [spread, rise]: [f32; 2],
    ) -> DropFrame {
        let vertical = matches!(placement.side, Side::Top | Side::Bottom);
        let [x, y, ..] = rect;
        let cross = usize::from(!vertical);
        let axis = 1 - cross;
        let across = rect[cross];
        let span = rect[cross + 2];
        let length = rect[axis + 2];
        let source = anchor[cross + 2];
        let gap = placement.gap.max(0.0);
        let reverse =
            self.origin[axis] + rect[axis] + length * 0.5 < anchor[axis] + anchor[axis + 2] * 0.5;
        let flipped = reverse != matches!(placement.side, Side::Top | Side::Left);
        let along = if flipped {
            rect[axis]
                + if reverse {
                    -gap - placement.overlap
                } else {
                    gap + placement.overlap
                }
        } else {
            rect[axis]
        };
        let point = placement.point_anchor(anchor);
        let grown = [
            stretch(spread, rect[2], placement.margin as f32),
            stretch(rise, rect[3], placement.margin as f32),
        ];
        if placement.centered {
            let middle = [rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5];
            let size = CENTERED_FROM + (1.0 - CENTERED_FROM) * rise.min(1.0);
            return DropFrame {
                opacity: 1.0,
                fade: smooth(rise / 0.8),
                ..DropFrame::around(holder, rect, radius, middle, size, grown)
            };
        }
        if let Some(at) = self.hovered.filter(|_| point && self.returning) {
            return DropFrame::around(holder, rect, radius, at, expand(rise), grown);
        }
        let seed = source.clamp(88.0, 136.0).min(span * 0.8);
        let pivot = match self.pointer {
            Some(point) => point[cross] - self.origin[cross] - across,
            None if point => anchor[cross] - self.origin[cross] - across,
            None if source <= 1.0 || placement.from_center => {
                anchor[cross] + source * 0.5 - self.origin[cross] - across
            }
            None => match placement.align {
                Align::Start => seed * 0.5,
                Align::Center => span * 0.5,
                Align::End => span - seed * 0.5,
            },
        };
        let room = pivot.min(span - pivot).max(0.0);
        let seed = seed.min((2.0 * room).max(60.0));
        let sheet = if placement.sheet {
            smooth((span - 160.0) / 500.0)
        } else {
            0.0
        };
        let blend = |drop: f32, wide: f32| drop + (wide - drop) * sheet;
        let t = rise.min(1.0);
        let emerge = smooth(t / 0.55);
        let bud = blend(seed * (0.16 + 0.84 * emerge), span * 0.36);
        let spread = blend(spread * (0.55 + 0.45 * spread), spread);
        let bloom = blend(expand(spread), spread.min(1.0));
        let growth = blend(expand(t), t * (0.48 + 0.52 * t));
        let release = blend(expand(t), smooth((t - 0.55) / 0.45));
        let lift = emerge * (1.0 - smooth((t - 0.68) / 0.32));
        let height = 10.0 + (seed * 0.52 - 10.0) * (1.0 - sheet).powi(2);
        let reach = height.min(gap * 6.0).min(length * 0.32) * lift;
        let breadth = bud + (span - bud) * bloom;
        let offset = (pivot - bud * 0.5).clamp(0.0, span - bud) * (1.0 - bloom);
        let left = across + offset;
        let depth = (length - reach) * growth;
        let pull = gap * (1.0 - release) - reach;
        let top = along
            + if reverse {
                length - depth + pull
            } else {
                -pull
            };
        let margin = placement.margin as f32;
        let wider = stretch(spread, span - bud, margin);
        let longer = stretch(rise, length + gap, margin);
        let edge = left - wider * (pivot / span.max(1.0)).clamp(0.0, 1.0);
        let far = if reverse { top - longer } else { top };
        let extent = if vertical {
            [edge, far, breadth + wider, depth + longer]
        } else {
            [far, edge, depth + longer, breadth + wider]
        };
        let radius = (radius + seed * 0.45 * (1.0 - smooth((rise - 0.38) / 0.56)))
            .min(breadth.min(depth) * 0.5);
        let phase = rise * rise;
        let distance = (pivot - offset).min(offset + breadth - pivot);
        let wide = blend(seed, span * 0.30)
            .min(breadth)
            .min((2.0 * distance).max(blend(bud, 48.0)))
            * smooth(rise / 0.16);
        let bridge = if phase < 0.9 && gap > 0.0 && wide > 0.5 {
            let inset = wide * 0.5;
            let center =
                (across + pivot).clamp(left + inset, (left + breadth - inset).max(left + inset));
            Some(Bridge {
                side: match (vertical, reverse) {
                    (true, true) => Side::Bottom,
                    (true, false) => Side::Top,
                    (false, true) => Side::Right,
                    (false, false) => Side::Left,
                },
                center,
                tip: point.then_some(across + pivot),
                width: wide,
                end: if point {
                    anchor[axis] - self.origin[axis]
                } else if reverse {
                    along + length + gap
                } else {
                    along - gap
                },
                progress: phase,
            })
        } else {
            None
        };
        let scale = (extent[axis + 2] / length.max(1.0))
            .min(extent[cross + 2] / span.max(1.0))
            .max(0.001);
        let follow = CONTENT_STRETCH + (1.0 - CONTENT_STRETCH) * smooth((1.0 - scale) / 0.1);
        let across_shift = (edge - across + (breadth + wider - span * scale) * 0.5) * follow;
        let along_shift =
            along - rect[axis] + (far - along + (depth + longer - length * scale) * 0.5) * follow;
        let scale = 1.0 + (scale - 1.0) * follow;
        let (dx, dy) = if vertical {
            (across_shift, along_shift)
        } else {
            (along_shift, across_shift)
        };
        DropFrame {
            holder,
            rect: extent,
            radius,
            bridge,
            content: Affine::around((x, y), Pose::new(dx, dy, scale, 0.0, 1.0)),
            opacity: smooth((scale - 0.44) / 0.41),
            fade: 1.0,
        }
    }
}
