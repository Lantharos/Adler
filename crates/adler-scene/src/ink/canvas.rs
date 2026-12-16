use std::sync::{Arc, Mutex, MutexGuard};

use tiny_skia::{Pixmap, Transform};

use crate::Region;
use crate::image::next_id;
use crate::ink::stroke::{Area, Stroke};

struct Pixels {
    pixmap: Pixmap,
    changed: Region,
}

#[derive(Clone)]
pub struct Canvas {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pixels: Arc<Mutex<Pixels>>,
}

impl Canvas {
    pub(crate) fn new(width: u32, height: u32) -> Option<Self> {
        Some(Self {
            id: next_id(),
            width,
            height,
            pixels: Arc::new(Mutex::new(Pixels {
                pixmap: Pixmap::new(width, height)?,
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
        let bytes = pixels.pixmap.data()
            [changed.y0 as usize * stride..changed.y1 as usize * stride]
            .chunks_exact(stride)
            .flat_map(|row| &row[left..right])
            .copied()
            .collect();
        Some((changed, bytes))
    }

    pub(crate) fn redraw<'a>(
        &self,
        region: Region,
        scale: f32,
        strokes: impl Iterator<Item = &'a Stroke>,
    ) {
        let region = region.intersect(Region::new(0, 0, self.width as i32, self.height as i32));
        let Some(mut layer) = Pixmap::new(region.width(), region.height()) else {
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
        let mut target = layer.as_mut();
        for stroke in strokes {
            stroke.paint_within(&mut target, transform, within);
        }
        let mut pixels = self.pixels();
        let stride = self.width as usize * 4;
        let width = region.width() as usize * 4;
        for (row, drawn) in layer.data().chunks_exact(width).enumerate() {
            let start = (region.y0 as usize + row) * stride + region.x0 as usize * 4;
            pixels.pixmap.data_mut()[start..start + width].copy_from_slice(drawn);
        }
        pixels.changed = pixels.changed.union(region);
    }
}
