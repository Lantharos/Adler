use std::time::Instant;

use super::Spring;

const SETTLE: Spring = Spring::SNAPPY;
const CLOSE_ENOUGH: f32 = 0.25;

struct Flight {
    start: Instant,
    offset: [f32; 2],
    velocity: [f32; 2],
}

pub(crate) struct Resize {
    target: [f32; 2],
    flight: Option<Flight>,
    pub(crate) shown: [f32; 2],
}

impl Resize {
    pub(crate) fn at(size: [f32; 2]) -> Self {
        Self {
            target: size,
            flight: None,
            shown: size,
        }
    }

    pub(crate) fn moving(&self) -> bool {
        self.flight.is_some()
    }

    pub(crate) fn advance(&mut self, target: [f32; 2], now: Instant) -> [f32; 2] {
        if target != self.target {
            let (value, velocity) = self.state(now);
            self.flight = Some(Flight {
                start: now,
                offset: [value[0] - target[0], value[1] - target[1]],
                velocity,
            });
            self.target = target;
        }
        let (value, velocity) = self.state(now);
        let settled = (0..2).all(|axis| {
            (value[axis] - self.target[axis]).abs() < CLOSE_ENOUGH && velocity[axis].abs() < 1.0
        });
        if settled {
            self.flight = None;
        }
        self.shown = if settled { self.target } else { value };
        self.shown
    }

    fn state(&self, now: Instant) -> ([f32; 2], [f32; 2]) {
        let Some(flight) = &self.flight else {
            return (self.target, [0.0; 2]);
        };
        let seconds = now.duration_since(flight.start).as_secs_f32();
        let axis =
            |index: usize| SETTLE.state(flight.offset[index], flight.velocity[index], seconds);
        let (width, height) = (axis(0), axis(1));
        (
            [self.target[0] + width.0, self.target[1] + height.0],
            [width.1, height.1],
        )
    }
}
