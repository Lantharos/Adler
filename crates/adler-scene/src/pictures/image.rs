use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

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

    pub(super) fn covers(&self, fit: Fit, size: [f32; 2]) -> bool {
        let natural = [self.width as f32, self.height as f32];
        let longest = natural[0].max(natural[1]);
        fit.scale(natural, size) * longest <= longest + 1.0
    }
}
