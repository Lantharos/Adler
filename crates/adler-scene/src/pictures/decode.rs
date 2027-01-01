use std::fs::File;
use std::io::{BufRead, Cursor, Read, Seek};
use std::path::{Path, PathBuf};

use fast_image_resize::images::{Image as Pixels, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use resvg::usvg;

use super::image::{Fit, Image};
use crate::Error;

const MAX_IMAGE_DIM: u32 = 8192;
const MAX_IMAGE_ALLOC: u64 = 128 * 1024 * 1024;
const MAX_SVG_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SVG_RENDER_SIZE: f32 = 4096.0;
const ICON_THEME: &str = "/icons/hicolor/";
const APP_ICONS: &str = "/apps/";
const OWN_ICONS: &str = "/luft/app-icons/";
const ICON_SIZES: [u32; 6] = [48, 64, 96, 128, 256, 512];
const ROUNDING: f32 = 0.01;

pub(super) struct Decoded {
    pub(super) image: Image,
    pub(super) full: bool,
}

pub(super) fn decode(source: &str, fit: Fit, size: [f32; 2]) -> Result<Decoded, Error> {
    if source.starts_with("<svg") {
        return render(source.as_bytes(), "", |natural| fit.scale(natural, size));
    }
    let path = Path::new(source);
    if is_svg(path) {
        return render(&read_svg(path)?, "", |natural| fit.scale(natural, size));
    }
    let app_icon =
        source.contains(ICON_THEME) && source.contains(APP_ICONS) || source.contains(OWN_ICONS);
    let read = |path: &Path| {
        let image = read_raster(path)?;
        Ok::<_, Error>(if app_icon { image.filled() } else { image })
    };
    if let Some(icon) = smaller_icon(source, size) {
        let decoded = shrink(read(&icon)?, fit, size)?;
        if decoded.image.covers(fit, size) {
            return Ok(Decoded {
                full: false,
                ..decoded
            });
        }
    }
    shrink(read(path)?, fit, size)
}

impl Image {
    pub fn open(path: &Path, svg_size: u32) -> Result<Self, Error> {
        if is_svg(path) {
            return Self::styled_svg(&read_svg(path)?, svg_size, "");
        }
        read_raster(path)
    }

    /// Reads a picture that's in memory, such as a PNG.
    pub fn decode(data: &[u8]) -> Result<Self, Error> {
        read_pixels(image::ImageReader::new(Cursor::new(data)))
    }

    pub fn styled_svg(data: &[u8], size: u32, style_sheet: &str) -> Result<Self, Error> {
        let size = [size as f32; 2];
        let decoded = render(data, style_sheet, |natural| {
            Fit::Contain.scale(natural, size)
        })?;
        Ok(decoded.image)
    }
}

fn is_svg(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "svg")
}

fn smaller_icon(source: &str, size: [f32; 2]) -> Option<PathBuf> {
    let (theme, icon) = source.split_once(ICON_THEME)?;
    let (folder, name) = icon.split_once('/')?;
    let listed: u32 = folder.split_once('x')?.0.parse().ok()?;
    ICON_SIZES
        .into_iter()
        .filter(|&offered| offered < listed && offered as f32 >= size[0].max(size[1]))
        .map(|offered| PathBuf::from(format!("{theme}{ICON_THEME}{offered}x{offered}/{name}")))
        .find(|path| path.is_file())
}

fn read_raster(path: &Path) -> Result<Image, Error> {
    if !path.metadata()?.is_file() {
        return Err("the image path is not a regular file".into());
    }
    read_pixels(image::ImageReader::open(path)?)
}

fn read_pixels(reader: image::ImageReader<impl BufRead + Seek>) -> Result<Image, Error> {
    let mut reader = reader.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIM);
    limits.max_image_height = Some(MAX_IMAGE_DIM);
    limits.max_alloc = Some(MAX_IMAGE_ALLOC);
    reader.limits(limits);
    let decoded = reader.decode()?;
    let translucent = decoded.color().has_alpha();
    let decoded = decoded.into_rgba8();
    let (width, height) = decoded.dimensions();
    if width == 0 || height == 0 {
        return Err("the image has no size".into());
    }
    let mut pixels = decoded.into_raw();
    if translucent {
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
            }
        }
    }
    Ok(Image::from_premultiplied(width, height, pixels))
}

fn shrink(image: Image, fit: Fit, size: [f32; 2]) -> Result<Decoded, Error> {
    let scale = fit.scale([image.width as f32, image.height as f32], size);
    let [width, height] = [image.width, image.height].map(|side| pixels_across(side as f32, scale));
    if width + 1 >= image.width && height + 1 >= image.height {
        return Ok(Decoded { image, full: true });
    }
    let source = ImageRef::new(image.width, image.height, &image.pixels, PixelType::U8x4)?;
    let mut shrunk = Pixels::new(width, height, PixelType::U8x4);
    Resizer::new().resize(
        &source,
        &mut shrunk,
        &ResizeOptions::new()
            .resize_alg(ResizeAlg::Convolution(FilterType::Hamming))
            .use_alpha(false),
    )?;
    Ok(Decoded {
        image: Image::from_premultiplied(width, height, shrunk.into_vec()),
        full: false,
    })
}

fn pixels_across(side: f32, scale: f32) -> u32 {
    ((side * scale - ROUNDING).ceil() as u32).max(1)
}

fn read_svg(path: &Path) -> Result<Vec<u8>, Error> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err("the svg path is not a regular file".into());
    }
    let mut data = Vec::new();
    file.take(MAX_SVG_FILE_BYTES + 1).read_to_end(&mut data)?;
    if data.len() as u64 > MAX_SVG_FILE_BYTES {
        return Err("the svg file is too large".into());
    }
    Ok(data)
}

fn render(
    data: &[u8],
    style_sheet: &str,
    scale: impl FnOnce([f32; 2]) -> f32,
) -> Result<Decoded, Error> {
    let options = usvg::Options {
        style_sheet: (!style_sheet.is_empty()).then(|| style_sheet.to_owned()),
        ..usvg::Options::default()
    };
    let mut resolvers = usvg::Resolvers::default();
    resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
    let tree = usvg::Tree::from_data(data, &options, &resolvers)?;
    let natural = [tree.size().width(), tree.size().height()];
    let longest = natural[0].max(natural[1]);
    if !longest.is_finite() || longest <= 0.0 {
        return Err("the icon has no size".into());
    }
    let largest = MAX_SVG_RENDER_SIZE / longest;
    let wanted = scale(natural);
    let [width, height] = natural.map(|side| pixels_across(side, wanted.min(largest)));
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height).ok_or("the icon has no size")?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(
            width as f32 / natural[0],
            height as f32 / natural[1],
        ),
        &mut pixmap.as_mut(),
    );
    Ok(Decoded {
        image: Image::from_premultiplied(width, height, pixmap.take()),
        full: wanted >= largest,
    })
}
