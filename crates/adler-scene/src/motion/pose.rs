#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose(pub(crate) [f32; 5]);

const X: usize = 0;
const Y: usize = 1;
const SCALE: usize = 2;
const ROTATE: usize = 3;
const OPACITY: usize = 4;
const RESTING: [f32; 5] = [0.0, 0.0, 1.0, 0.0, 1.0];
const CLOSE_ENOUGH: [f32; 5] = [0.01, 0.01, 0.0005, 0.01, 0.002];

impl Pose {
    pub(crate) fn minus(self, other: Pose) -> [f32; 5] {
        std::array::from_fn(|channel| self.0[channel] - other.0[channel])
    }

    pub(crate) const REST: Self = Self(RESTING);

    pub(crate) fn new(x: f32, y: f32, scale: f32, rotate: f32, opacity: f32) -> Self {
        Self([x, y, scale, rotate, opacity])
    }

    pub(crate) fn x(self) -> f32 {
        self.0[X]
    }

    pub(crate) fn y(self) -> f32 {
        self.0[Y]
    }

    pub(crate) fn scale(self) -> f32 {
        self.0[SCALE]
    }

    pub(crate) fn rotate(self) -> f32 {
        self.0[ROTATE]
    }

    pub(crate) fn opacity(self) -> f32 {
        self.0[OPACITY]
    }

    pub(crate) fn offset(self, x: f32, y: f32) -> Self {
        let mut moved = self;
        moved.0[X] += x;
        moved.0[Y] += y;
        moved
    }

    pub(crate) fn on_pixels(self, scale: f32) -> Self {
        let mut placed = self;
        placed.0[X] = (self.0[X] * scale).round() / scale;
        placed.0[Y] = (self.0[Y] * scale).round() / scale;
        placed
    }

    pub(crate) fn transparent(self) -> Self {
        let mut faded = self;
        faded.0[OPACITY] = 0.0;
        faded
    }

    pub(crate) fn near(channel: usize, offset: f32) -> bool {
        offset.abs() < CLOSE_ENOUGH[channel]
    }
}
