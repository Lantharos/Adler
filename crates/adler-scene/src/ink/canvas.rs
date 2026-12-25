use std::sync::{Arc, Mutex, MutexGuard, Weak};

use tiny_skia::{Pixmap, Transform};

use crate::Region;
use crate::ink::stroke::{Area, Stroke};
use crate::pictures::next_id;

struct Pixels {
    pixmap: Pixmap,
    scratch: Vec<u8>,
    changed: Region,
}

#[derive(Clone)]
pub struct Canvas {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pixels: Arc<Mutex<Pixels>>,
}

pub struct WeakCanvas(Weak<Mutex<Pixels>>);

impl WeakCanvas {
    pub fn gone(&self) -> bool {
        self.0.strong_count() == 0
    }
}

impl Canvas {
    pub fn downgrade(&self) -> WeakCanvas {
        WeakCanvas(Arc::downgrade(&self.pixels))
    }

    pub(crate) fn new(width: u32, height: u32) -> Option<Self> {
        Some(Self {
            id: next_id(),
            width,
            height,
            pixels: Arc::new(Mutex::new(Pixels {
                pixmap: Pixmap::new(width, height)?,
                scratch: Vec::new(),
                changed: Region::default(),
            })),
        })
    }

    fn pixels(&self) -> MutexGuard<'_, Pixels> {
        self.pixels
            .lock()
            .expect("drawing never panics while it holds the pixels")
    }

    pub fn take_changed(&self, whole: bool) -> Option<(Region, Vec<u8>)> {
        let mut pixels = self.pixels();
        let full = Region::new(0, 0, self.width as i32, self.height as i32);
        let changed = if whole {
            full
        } else {
            pixels.changed.intersect(full)
        };
        pixels.changed = Region::default();
        if changed.is_empty() {
            return None;
        }
        let stride = self.width as usize * 4;
        let (left, right) = (changed.x0 as usize * 4, changed.x1 as usize * 4);
        let row_bytes = right - left;
        let mut bytes = Vec::with_capacity(row_bytes * changed.height() as usize);
        for row in pixels.pixmap.data()[changed.y0 as usize * stride..changed.y1 as usize * stride]
            .chunks_exact(stride)
        {
            bytes.extend_from_slice(&row[left..right]);
        }
        Some((changed, bytes))
    }

    pub(crate) fn redraw<'a>(
        &self,
        region: Region,
        scale: f32,
        strokes: impl Iterator<Item = &'a Stroke>,
    ) {
        let region = region.intersect(Region::new(0, 0, self.width as i32, self.height as i32));
        let (rw, rh) = (region.width(), region.height());
        if rw == 0 || rh == 0 {
            return;
        }
        let needed = rw as usize * rh as usize * 4;
        let mut pixels = self.pixels();
        if pixels.scratch.len() < needed {
            pixels.scratch.resize(needed, 0);
        } else {
            pixels.scratch[..needed].fill(0);
        }
        let Some(mut target) =
            tiny_skia::PixmapMut::from_bytes(&mut pixels.scratch[..needed], rw, rh)
        else {
            return;
        };
        let transform = Transform::from_scale(scale, scale)
            .post_translate(-region.x0 as f32, -region.y0 as f32);
        let within: Area = [
            region.x0 as f32 / scale,
            region.y0 as f32 / scale,
            region.x1 as f32 / scale,
            region.y1 as f32 / scale,
        ];
        for stroke in strokes {
            stroke.paint_within(&mut target, transform, within);
        }
        let stride = self.width as usize * 4;
        let width = rw as usize * 4;
        let Pixels {
            pixmap,
            scratch,
            changed,
        } = &mut *pixels;
        let dst = pixmap.data_mut();
        for (row, drawn) in scratch[..needed].chunks_exact(width).enumerate() {
            let start = (region.y0 as usize + row) * stride + region.x0 as usize * 4;
            dst[start..start + width].copy_from_slice(drawn);
        }
        *changed = changed.union(region);
    }
}
