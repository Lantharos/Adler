use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::Error;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

const MAX_IMAGE_DIM: u32 = 8192;
const MAX_IMAGE_ALLOC: u64 = 128 * 1024 * 1024;
const MAX_SVG_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SVG_RENDER_SIZE: u32 = 4096;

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

    pub fn open(path: &Path, svg_size: u32) -> Result<Self, Error> {
        if !path.metadata()?.is_file() {
            return Err("the image path is not a regular file".into());
        }
        if path.extension().is_some_and(|extension| extension == "svg") {
            return Self::open_svg(path, svg_size);
        }
        let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_IMAGE_DIM);
        limits.max_image_height = Some(MAX_IMAGE_DIM);
        limits.max_alloc = Some(MAX_IMAGE_ALLOC);
        reader.limits(limits);
        let decoded = reader.decode()?.into_rgba8();
        let (width, height) = decoded.dimensions();
        if width == 0 || height == 0 {
            return Err("the image has no size".into());
        }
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
        let file = File::open(path)?;
        if !file.metadata()?.is_file() {
            return Err("the svg path is not a regular file".into());
        }
        let mut data = Vec::new();
        file.take(MAX_SVG_FILE_BYTES + 1).read_to_end(&mut data)?;
        if data.len() as u64 > MAX_SVG_FILE_BYTES {
            return Err("the svg file is too large".into());
        }
        Self::svg(&data, size)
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
        let size = size.clamp(1, MAX_SVG_RENDER_SIZE);
        let mut resolvers = resvg::usvg::Resolvers::default();
        resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
        let tree = resvg::usvg::Tree::from_data(data, &options, &resolvers)?;
        let natural = tree.size();
        let longest = natural.width().max(natural.height());
        if !longest.is_finite() || longest <= 0.0 {
            return Err("the icon has no size".into());
        }
        let scale = size as f32 / longest;
        let width = ((natural.width() * scale).ceil() as u32).clamp(1, MAX_SVG_RENDER_SIZE);
        let height = ((natural.height() * scale).ceil() as u32).clamp(1, MAX_SVG_RENDER_SIZE);
        let mut pixmap =
            resvg::tiny_skia::Pixmap::new(width, height).ok_or("the icon has no size")?;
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
