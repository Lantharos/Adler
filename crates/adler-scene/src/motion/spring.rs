use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub duration: f32,
    pub bounce: f32,
}

impl Spring {
    pub const SNAPPY: Self = Self {
        duration: 0.25,
        bounce: 0.0,
    };
    pub const PRESS: Self = Self {
        duration: 0.14,
        bounce: 0.0,
    };
    pub const RELEASE: Self = Self {
        duration: 0.26,
        bounce: 0.3,
    };
    pub const QUICK: Self = Self {
        duration: 0.15,
        bounce: 0.0,
    };
    pub const THROWN: Self = Self {
        duration: 0.4,
        bounce: 0.12,
    };
    pub const ARRIVE: Self = Self {
        duration: 0.32,
        bounce: 0.35,
    };
    pub const SMOOTH: Self = Self {
        duration: 0.35,
        bounce: 0.0,
    };
    pub const FOLLOW: Self = Self {
        duration: 0.0,
        bounce: 0.0,
    };

    pub(crate) fn state(self, offset: f32, velocity: f32, seconds: f32) -> (f32, f32) {
        if !self.duration.is_finite() || self.duration <= 0.0 || !seconds.is_finite() {
            return (0.0, 0.0);
        }
        let bounce = if self.bounce.is_finite() {
            self.bounce.clamp(-0.999, 0.999)
        } else {
            0.0
        };
        let omega = TAU / self.duration;
        let zeta = if bounce >= 0.0 {
            1.0 - bounce
        } else {
            1.0 / (1.0 + bounce)
        };
        if zeta < 1.0 - 1e-6 {
            let damped = omega * (1.0 - zeta * zeta).sqrt();
            let b = (velocity + zeta * omega * offset) / damped;
            let decay = (-zeta * omega * seconds).exp();
            let (sin, cos) = (damped * seconds).sin_cos();
            return (
                decay * (offset * cos + b * sin),
                decay
                    * ((b * damped - zeta * omega * offset) * cos
                        - (offset * damped + zeta * omega * b) * sin),
            );
        }
        if zeta - 1.0 < 1e-6 {
            let b = velocity + omega * offset;
            let decay = (-omega * seconds).exp();
            return (
                (offset + b * seconds) * decay,
                (b - omega * (offset + b * seconds)) * decay,
            );
        }
        let root = omega * (zeta * zeta - 1.0).sqrt();
        let r1 = -zeta * omega + root;
        let r2 = -zeta * omega - root;
        let c2 = (velocity - r1 * offset) / (r2 - r1);
        let c1 = offset - c2;
        let (e1, e2) = ((r1 * seconds).exp(), (r2 * seconds).exp());
        (c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
    }
}
