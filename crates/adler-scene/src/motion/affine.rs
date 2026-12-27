use super::Pose;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Affine {
    scale: f32,
    cos: f32,
    sin: f32,
    x: f32,
    y: f32,
}

impl Affine {
    pub(crate) const IDENTITY: Self = Self {
        scale: 1.0,
        cos: 1.0,
        sin: 0.0,
        x: 0.0,
        y: 0.0,
    };

    pub(crate) fn around(origin: (f32, f32), pose: Pose) -> Self {
        if pose == Pose::REST {
            return Self::IDENTITY;
        }
        let (sin, cos) = pose.rotate().to_radians().sin_cos();
        let scale = pose.scale();
        let turned = (
            scale * (cos * origin.0 - sin * origin.1),
            scale * (sin * origin.0 + cos * origin.1),
        );
        Self {
            scale,
            cos,
            sin,
            x: origin.0 - turned.0 + pose.x(),
            y: origin.1 - turned.1 + pose.y(),
        }
    }

    pub(crate) fn then(self, inner: Self) -> Self {
        let (x, y) = self.apply((inner.x, inner.y));
        Self {
            scale: self.scale * inner.scale,
            cos: self.cos * inner.cos - self.sin * inner.sin,
            sin: self.sin * inner.cos + self.cos * inner.sin,
            x,
            y,
        }
    }

    pub(crate) fn magnified(self, factor: f32) -> Self {
        Self {
            x: self.x * factor,
            y: self.y * factor,
            ..self
        }
    }

    pub(crate) fn on_pixels(self, scale: f32) -> Self {
        Self {
            x: (self.x * scale).round() / scale,
            y: (self.y * scale).round() / scale,
            ..self
        }
    }

    pub(crate) fn scale(self) -> f32 {
        self.scale
    }

    pub(crate) fn apply(self, (x, y): (f32, f32)) -> (f32, f32) {
        (
            self.scale * (self.cos * x - self.sin * y) + self.x,
            self.scale * (self.sin * x + self.cos * y) + self.y,
        )
    }

    pub(crate) fn unapply(self, (x, y): (f32, f32)) -> (f32, f32) {
        if self == Self::IDENTITY {
            return (x, y);
        }
        if self.scale == 0.0 {
            return (f32::NAN, f32::NAN);
        }
        let (dx, dy) = ((x - self.x) / self.scale, (y - self.y) / self.scale);
        (
            self.cos * dx + self.sin * dy,
            -self.sin * dx + self.cos * dy,
        )
    }

    pub(crate) fn fold(self, [x, y, width, height]: [f32; 4]) -> ([f32; 4], [f32; 2]) {
        if self == Self::IDENTITY {
            return ([x, y, width, height], [1.0, 0.0]);
        }
        let (center_x, center_y) = self.apply((x + width / 2.0, y + height / 2.0));
        let (width, height) = (width * self.scale, height * self.scale);
        (
            [
                center_x - width / 2.0,
                center_y - height / 2.0,
                width,
                height,
            ],
            [self.cos, self.sin],
        )
    }
}

pub(crate) fn bounds([x, y, width, height]: [f32; 4], [cos, sin]: [f32; 2]) -> [f32; 4] {
    let half_width = (cos.abs() * width + sin.abs() * height) / 2.0;
    let half_height = (sin.abs() * width + cos.abs() * height) / 2.0;
    let (center_x, center_y) = (x + width / 2.0, y + height / 2.0);
    [
        center_x - half_width,
        center_y - half_height,
        half_width * 2.0,
        half_height * 2.0,
    ]
}
