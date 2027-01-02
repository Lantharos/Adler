//! Writes a PDF with a picture on every page.

use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;

use image::codecs::jpeg::JpegDecoder;
use image::metadata::Orientation;
use image::{ColorType, DynamicImage, ImageDecoder, ImageReader};
use miniz_oxide::deflate::compress_to_vec_zlib;
use thermal_desktop::printing::PreparedPrint;

use crate::{Error, Result};

const POINTS_PER_MM: f64 = 72.0 / 25.4;
const COMPRESSION: u8 = 6;
/// Objects of the whole document come first, and then three for every page.
const FIRST_PAGE: usize = 3;
const PER_PAGE: usize = 3;

struct Picture {
    size: (u32, u32),
    /// How the picture is turned before it is shown, which its data isn't.
    turned: Orientation,
    color_space: &'static str,
    filter: &'static str,
    data: Vec<u8>,
}

/// Where a page's picture can be, in points from its lower left corner.
#[derive(Clone, Copy)]
struct Paper {
    size: [f64; 2],
    start: [f64; 2],
    room: [f64; 2],
}

pub(super) fn pages(files: &[impl AsRef<Path>], prepared: &PreparedPrint) -> Result<Vec<u8>> {
    let paper = Paper::of(prepared);
    let chosen = |page: usize| {
        prepared.ranges().is_none_or(|ranges| {
            ranges
                .iter()
                .any(|&(first, last)| (first as usize..=last as usize).contains(&page))
        })
    };
    let files: Vec<&Path> = files
        .iter()
        .enumerate()
        .filter(|&(at, _)| chosen(at + 1))
        .map(|(_, file)| file.as_ref())
        .collect();
    if files.is_empty() {
        return Err("none of the pictures are on the chosen pages".into());
    }
    let mut document = Document::start(files.len());
    for file in files {
        let picture = Picture::read(file)
            .map_err(|error| format!("{} can't be printed: {error}", file.display()))?;
        document.page(&picture, paper);
    }
    Ok(document.end())
}

impl Paper {
    fn of(prepared: &PreparedPrint) -> Self {
        let paper = prepared.paper;
        let (width, height) = match paper.landscape {
            true => (paper.height_mm, paper.width_mm),
            false => (paper.width_mm, paper.height_mm),
        };
        let [top, right, bottom, left] = prepared.margins_mm;
        Self {
            size: [width, height].map(|side| side * POINTS_PER_MM),
            start: [left, bottom].map(|side| side * POINTS_PER_MM),
            room: [width - left - right, height - top - bottom].map(|side| side * POINTS_PER_MM),
        }
    }
}

impl Picture {
    fn read(file: &Path) -> Result<Self, Error> {
        let data = fs::read(file)?;
        if data.starts_with(&[0xff, 0xd8, 0xff]) {
            let mut decoder = JpegDecoder::new(Cursor::new(&data))?;
            let color_space = match decoder.color_type() {
                ColorType::L8 => Some("/DeviceGray"),
                ColorType::Rgb8 if decoder.original_color_type() == ColorType::Rgb8.into() => {
                    Some("/DeviceRGB")
                }
                _ => None,
            };
            if let Some(color_space) = color_space {
                return Ok(Self {
                    size: decoder.dimensions(),
                    turned: decoder.orientation()?,
                    color_space,
                    filter: "/DCTDecode",
                    data,
                });
            }
        }
        let mut decoder = ImageReader::new(Cursor::new(&data))
            .with_guessed_format()?
            .into_decoder()?;
        let turned = decoder.orientation()?;
        let pixels = DynamicImage::from_decoder(decoder)?.into_rgba8();
        let on_paper: Vec<u8> = pixels
            .as_raw()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[red, green, blue, alpha]| {
                [red, green, blue].map(|channel| over_white(channel, alpha))
            })
            .collect();
        Ok(Self {
            size: pixels.dimensions(),
            turned,
            color_space: "/DeviceRGB",
            filter: "/FlateDecode",
            data: compress_to_vec_zlib(&on_paper, COMPRESSION),
        })
    }

    /// The matrix that puts the picture in the middle of the room there is, as large as it gets.
    fn placed(&self, paper: Paper) -> [f64; 6] {
        let [a, b, c, d] = turn(self.turned);
        let (width, height) = (f64::from(self.size.0), f64::from(self.size.1));
        let [wide, high] = match a == 0.0 {
            true => [height, width],
            false => [width, height],
        };
        let scale = (paper.room[0] / wide).min(paper.room[1] / high);
        let (wide, high) = (wide * scale, high * scale);
        let middle = [0, 1].map(|axis| paper.start[axis] + paper.room[axis] / 2.0);
        let [a, b, c, d] = [a * wide, b * high, c * wide, d * high];
        [
            a,
            b,
            c,
            d,
            middle[0] - (a + c) / 2.0,
            middle[1] - (b + d) / 2.0,
        ]
    }
}

fn over_white(channel: u8, alpha: u8) -> u8 {
    let (channel, alpha) = (u32::from(channel), u32::from(alpha));
    ((channel * alpha + 255 * (255 - alpha) + 127) / 255) as u8
}

/// Where the picture's own right and up point once it is turned, with up being up.
fn turn(turned: Orientation) -> [f64; 4] {
    match turned {
        Orientation::NoTransforms => [1.0, 0.0, 0.0, 1.0],
        Orientation::FlipHorizontal => [-1.0, 0.0, 0.0, 1.0],
        Orientation::Rotate180 => [-1.0, 0.0, 0.0, -1.0],
        Orientation::FlipVertical => [1.0, 0.0, 0.0, -1.0],
        Orientation::Rotate90 => [0.0, -1.0, 1.0, 0.0],
        Orientation::Rotate90FlipH => [0.0, -1.0, -1.0, 0.0],
        Orientation::Rotate270 => [0.0, 1.0, -1.0, 0.0],
        Orientation::Rotate270FlipH => [0.0, 1.0, 1.0, 0.0],
    }
}

struct Document {
    bytes: Vec<u8>,
    /// Where each object starts, the first of them being number 1.
    objects: Vec<usize>,
}

impl Document {
    fn start(pages: usize) -> Self {
        let mut document = Self {
            bytes: b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec(),
            objects: Vec::new(),
        };
        let kids: String = (0..pages)
            .map(|page| format!("{} 0 R ", FIRST_PAGE + page * PER_PAGE))
            .collect();
        document.object("<< /Type /Catalog /Pages 2 0 R >>", None);
        document.object(
            &format!("<< /Type /Pages /Count {pages} /Kids [{kids}] >>"),
            None,
        );
        document
    }

    fn page(&mut self, picture: &Picture, paper: Paper) {
        let page = self.objects.len() + 1;
        let [width, height] = paper.size;
        self.object(
            &format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width:.3} {height:.3}] /Contents {} 0 R /Resources << /XObject << /P {} 0 R >> >> >>",
                page + 1,
                page + 2
            ),
            None,
        );
        let [a, b, c, d, x, y] = picture.placed(paper);
        let shown = format!("q {a:.4} {b:.4} {c:.4} {d:.4} {x:.4} {y:.4} cm /P Do Q");
        self.object("<< ", Some(shown.as_bytes()));
        let (width, height) = picture.size;
        self.object(
            &format!(
                "<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /BitsPerComponent 8 /ColorSpace {} /Filter {} ",
                picture.color_space, picture.filter
            ),
            Some(&picture.data),
        );
    }

    /// Adds an object. One with data has its dictionary left open.
    fn object(&mut self, dictionary: &str, data: Option<&[u8]>) {
        self.objects.push(self.bytes.len());
        self.text(format_args!("{} 0 obj\n{dictionary}", self.objects.len()));
        if let Some(data) = data {
            self.text(format_args!("/Length {} >>\nstream\n", data.len()));
            self.bytes.extend_from_slice(data);
            self.text(format_args!("\nendstream"));
        }
        self.text(format_args!("\nendobj\n"));
    }

    fn end(mut self) -> Vec<u8> {
        let (table, count) = (self.bytes.len(), self.objects.len() + 1);
        self.text(format_args!("xref\n0 {count}\n0000000000 65535 f \n"));
        for at in std::mem::take(&mut self.objects) {
            self.text(format_args!("{at:010} 00000 n \n"));
        }
        self.text(format_args!(
            "trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n"
        ));
        self.bytes
    }

    fn text(&mut self, text: std::fmt::Arguments<'_>) {
        self.bytes
            .write_fmt(text)
            .expect("memory can be written to");
    }
}
