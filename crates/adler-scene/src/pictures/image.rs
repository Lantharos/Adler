use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const ICON_FILL: f32 = 0.88;
const SMALLEST_CROP: f32 = 0.6;
const VISIBLE_ALPHA: u8 = 128;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Fit {
    #[default]
    Cover,
    Contain,
}

impl Fit {
    pub(super) fn scale(self, natural: [f32; 2], size: [f32; 2]) -> f32 {
        let (across, down) = (size[0] / natural[0], size[1] / natural[1]);
        match self {
            Self::Cover => across.max(down),
            Self::Contain => across.min(down),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Image {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub pixels: Arc<[u8]>,
}

impl PartialEq for Image {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Image {
    pub fn from_premultiplied(width: u32, height: u32, pixels: Vec<u8>) -> Self {
        Self::from_premultiplied_arc(width, height, pixels.into())
    }

    pub fn from_premultiplied_arc(width: u32, height: u32, pixels: Arc<[u8]>) -> Self {
        let expected = usize::try_from(u64::from(width) * u64::from(height) * 4)
            .expect("image dimensions fit in memory");
        assert!(width > 0 && height > 0, "image dimensions are non-zero");
        assert_eq!(pixels.len(), expected, "pixels are RGBA");
        Self {
            id: next_id(),
            width,
            height,
            pixels,
        }
    }

    pub(super) fn filled(self) -> Self {
        let side = self.width;
        let Some([left, top, right, bottom]) = self.visible().filter(|_| side == self.height)
        else {
            return self;
        };
        let longest = (right - left).max(bottom - top) as f32;
        let kept = (longest / ICON_FILL)
            .max(side as f32 * SMALLEST_CROP)
            .round() as u32;
        if kept >= side {
            return self;
        }
        let start = |low: u32, high: u32| ((low + high).saturating_sub(kept) / 2).min(side - kept);
        let (x, y) = (start(left, right) as usize, start(top, bottom) as usize);
        let (row, width) = (side as usize * 4, kept as usize * 4);
        let pixels = self
            .pixels
            .chunks_exact(row)
            .skip(y)
            .take(kept as usize)
            .flat_map(|line| &line[x * 4..x * 4 + width])
            .copied()
            .collect();
        Self::from_premultiplied(kept, kept, pixels)
    }

    fn visible(&self) -> Option<[u32; 4]> {
        let mut bounds: Option<[u32; 4]> = None;
        for (line, y) in self.pixels.chunks_exact(self.width as usize * 4).zip(0..) {
            let shown = |pixel: &[u8; 4]| pixel[3] >= VISIBLE_ALPHA;
            let Some(first) = line.as_chunks::<4>().0.iter().position(shown) else {
                continue;
            };
            let last = line
                .as_chunks::<4>()
                .0
                .iter()
                .rposition(shown)
                .unwrap_or(first);
            let [left, top, right, _] = bounds.unwrap_or([first as u32, y, 0, 0]);
            bounds = Some([
                left.min(first as u32),
                top,
                right.max(last as u32 + 1),
                y + 1,
            ]);
        }
        bounds
    }

    pub(super) fn covers(&self, fit: Fit, size: [f32; 2]) -> bool {
        let natural = [self.width as f32, self.height as f32];
        let longest = natural[0].max(natural[1]);
        fit.scale(natural, size) * longest <= longest + 1.0
    }
}
