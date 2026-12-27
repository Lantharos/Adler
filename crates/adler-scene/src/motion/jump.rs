use std::time::Instant;

const SECONDS: f32 = 0.6;

#[derive(Clone, Debug, PartialEq)]
pub struct Jump {
    pub id: String,
    pub reach: [f32; 2],
    pub going: bool,
}

pub(crate) struct Jumping {
    started: Instant,
    lands: Option<f32>,
    pub(crate) shown: [f32; 2],
    pub(crate) seen: u64,
}

impl Jumping {
    pub(crate) fn from(now: Instant) -> Self {
        Self {
            started: now,
            lands: None,
            shown: [0.0; 2],
            seen: 0,
        }
    }

    pub(crate) fn advance(&mut self, jump: &Jump, now: Instant) -> bool {
        let jumps = now.saturating_duration_since(self.started).as_secs_f32() / SECONDS;
        self.lands = if jump.going {
            None
        } else {
            self.lands.or(Some(jumps.ceil()))
        };
        if self.lands.is_some_and(|lands| jumps >= lands) {
            return false;
        }
        let along = jumps.fract();
        let height = 4.0 * along * (1.0 - along);
        self.shown = jump.reach.map(|reach| reach * height);
        true
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_jump_lands_before_it_ends() {
        let start = Instant::now();
        let at = |jumps: f32| start + Duration::from_secs_f32(jumps * SECONDS);
        let mut jump = Jump {
            id: String::new(),
            reach: [0.0, -20.0],
            going: true,
        };
        let mut jumping = Jumping::from(start);
        assert!(jumping.advance(&jump, at(1.5)));
        assert!((jumping.shown[1] + 20.0).abs() < 0.01);
        jump.going = false;
        assert!(jumping.advance(&jump, at(1.75)));
        assert!((jumping.shown[1] + 15.0).abs() < 0.01);
        assert!(!jumping.advance(&jump, at(2.01)));
    }
}
