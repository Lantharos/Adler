use std::time::{Duration, Instant};

use super::{Pose, Spring};

const FRAME: f32 = 1.0 / 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Rest,
    Hover,
    Pressed,
}

struct Flight {
    spring: Spring,
    start: Instant,
    offset: [f32; 5],
    velocity: [f32; 5],
}

struct Queued {
    target: Pose,
    spring: Spring,
    at: Instant,
}

pub(crate) struct Animated {
    target: Pose,
    pub(crate) phase: Phase,
    flight: Option<Flight>,
    queued: Option<Queued>,
    pub(crate) shown: Pose,
    pub(crate) seen: u64,
}

impl Animated {
    pub(crate) fn at(pose: Pose, phase: Phase) -> Self {
        Self {
            target: pose,
            phase,
            flight: None,
            queued: None,
            shown: pose,
            seen: 0,
        }
    }

    pub(crate) fn follow_position(&mut self, target: Pose) {
        self.target.0[..2].copy_from_slice(&target.0[..2]);
        if let Some(queued) = &mut self.queued {
            queued.target.0[..2].copy_from_slice(&target.0[..2]);
        }
        if let Some(flight) = &mut self.flight {
            flight.offset[..2].fill(0.);
            flight.velocity[..2].fill(0.);
        }
    }

    pub(crate) fn aim(&mut self, target: Pose, spring: Spring, delay: Duration, now: Instant) {
        let aimed = self
            .queued
            .as_ref()
            .map_or(self.target, |queued| queued.target);
        if aimed == target {
            return;
        }
        if delay.is_zero() {
            self.queued = None;
            self.launch(target, spring, now);
        } else {
            self.queued = Some(Queued {
                target,
                spring,
                at: now + delay,
            });
        }
    }

    pub(crate) fn nudge(&mut self, x: f32, y: f32, spring: Spring, now: Instant) {
        let (value, velocity) = self.state(now);
        let offset = value.offset(x, y).minus(self.target);
        self.flight = Some(Flight {
            spring,
            start: now,
            offset,
            velocity,
        });
    }

    pub(crate) fn advance(&mut self, now: Instant) -> Pose {
        if let Some(queued) = self.queued.take_if(|queued| queued.at <= now) {
            self.launch(queued.target, queued.spring, queued.at);
        }
        let (value, velocity) = self.state(now);
        let settled = (0..5).all(|channel| {
            Pose::near(channel, value.0[channel] - self.target.0[channel])
                && Pose::near(channel, velocity[channel] * FRAME)
        });
        if settled {
            self.flight = None;
        }
        self.shown = if settled { self.target } else { value };
        self.shown
    }

    pub(crate) fn moving(&self) -> bool {
        self.flight.is_some() || self.queued.is_some()
    }

    pub(crate) fn resting(&self) -> bool {
        !self.moving() && self.target == Pose::REST
    }

    fn launch(&mut self, target: Pose, spring: Spring, now: Instant) {
        let (value, velocity) = self.state(now);
        let offset = value.minus(target);
        self.target = target;
        self.flight = Some(Flight {
            spring,
            start: now,
            offset,
            velocity,
        });
    }

    fn state(&self, now: Instant) -> (Pose, [f32; 5]) {
        let Some(flight) = &self.flight else {
            return (self.target, [0.0; 5]);
        };
        let seconds = now.saturating_duration_since(flight.start).as_secs_f32();
        let mut value = self.target;
        let mut velocity = [0.0; 5];
        for (channel, speed) in velocity.iter_mut().enumerate() {
            let (offset, moving) =
                flight
                    .spring
                    .state(flight.offset[channel], flight.velocity[channel], seconds);
            value.0[channel] += offset;
            *speed = moving;
        }
        (value, velocity)
    }
}
