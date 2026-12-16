use std::time::Instant;

use taffy::NodeId;

use super::Spring;

const CLOSE_ENOUGH: f32 = 0.25;
const AXES: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MorphEdge {
    Top,
    Bottom,
}

struct Flight {
    start: Instant,
    offset: [f32; AXES],
    velocity: [f32; AXES],
    spring: Spring,
}

pub(crate) struct Morph {
    holder: NodeId,
    target: [f32; AXES],
    flight: Option<Flight>,
    pub(crate) seen: u64,
}

impl Morph {
    pub(crate) fn at(holder: NodeId, target: [f32; AXES]) -> Self {
        Self {
            holder,
            target,
            flight: None,
            seen: 0,
        }
    }

    pub(crate) fn moving(&self) -> bool {
        self.flight.is_some()
    }

    pub(crate) fn advance(
        &mut self,
        holder: NodeId,
        target: [f32; AXES],
        spring: Spring,
        now: Instant,
    ) -> [f32; AXES] {
        let handed = holder != self.holder;
        self.holder = holder;
        if !handed && self.flight.is_none() {
            self.target = target;
            return target;
        }
        if target != self.target {
            let (value, velocity) = self.state(now);
            self.flight = Some(Flight {
                start: now,
                offset: std::array::from_fn(|axis| value[axis] - target[axis]),
                velocity,
                spring,
            });
            self.target = target;
        }
        let (value, velocity) = self.state(now);
        let settled = (0..AXES).all(|axis| {
            (value[axis] - self.target[axis]).abs() < CLOSE_ENOUGH && velocity[axis].abs() < 1.0
        });
        if settled {
            self.flight = None;
            return self.target;
        }
        value
    }

    fn state(&self, now: Instant) -> ([f32; AXES], [f32; AXES]) {
        let Some(flight) = &self.flight else {
            return (self.target, [0.0; AXES]);
        };
        let seconds = now.duration_since(flight.start).as_secs_f32();
        let states: [(f32, f32); AXES] = std::array::from_fn(|axis| {
            flight
                .spring
                .state(flight.offset[axis], flight.velocity[axis], seconds)
        });
        (
            std::array::from_fn(|axis| self.target[axis] + states[axis].0),
            std::array::from_fn(|axis| states[axis].1),
        )
    }
}
