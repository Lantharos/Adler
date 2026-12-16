use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::Error;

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
        assert_eq!(
            pixels.len(),
            width as usize * height as usize * 4,
            "pixels are RGBA"
        );
        Self {
            id: next_id(),
            width,
            height,
            pixels: pixels.into(),
        }
    }

    pub fn open(path: &Path, svg_size: u32) -> Result<Self, Error> {
        if path.extension().is_some_and(|extension| extension == "svg") {
            return Self::open_svg(path, svg_size);
        }
        let decoded = image::ImageReader::open(path)?
            .with_guessed_format()?
            .decode()?
            .into_rgba8();
        let (width, height) = decoded.dimensions();
        let mut pixels = decoded.into_raw();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
            }
        }
        Ok(Self::from_premultiplied(width, height, pixels))
    }

    fn open_svg(path: &Path, size: u32) -> Result<Self, Error> {
        Self::svg(&std::fs::read(path)?, size)
    }

    pub fn svg(data: &[u8], size: u32) -> Result<Self, Error> {
        Self::render_svg(data, size, resvg::usvg::Options::default())
    }

    pub fn styled_svg(data: &[u8], size: u32, style_sheet: &str) -> Result<Self, Error> {
        Self::render_svg(
            data,
            size,
            resvg::usvg::Options {
                style_sheet: Some(style_sheet.to_owned()),
                ..resvg::usvg::Options::default()
            },
        )
    }

    fn render_svg(data: &[u8], size: u32, options: resvg::usvg::Options) -> Result<Self, Error> {
        let tree =
            resvg::usvg::Tree::from_data(data, &options, &resvg::usvg::Resolvers::default())?;
        let natural = tree.size();
        let scale = size as f32 / natural.width().max(natural.height());
        let width = (natural.width() * scale).ceil() as u32;
        let height = (natural.height() * scale).ceil() as u32;
        let mut pixmap = resvg::tiny_skia::Pixmap::new(width.max(1), height.max(1))
            .ok_or("the icon has no size")?;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        Ok(Self::from_premultiplied(
            pixmap.width(),
            pixmap.height(),
            pixmap.take(),
        ))
    }
}
