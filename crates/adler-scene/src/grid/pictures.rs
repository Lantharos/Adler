use super::Grid;
use super::paint::Placed;
use crate::{DisplayList, Image, ImageQuad, Region};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridLayer {
    UnderBackgrounds,
    UnderText,
    OverText,
}

/// A picture among the cells of a grid. Those in one layer are drawn in the order they come in.
#[derive(Clone, Debug, PartialEq)]
pub struct GridPicture {
    pub image: Image,
    pub layer: GridLayer,
    /// Where it goes, in pixels of the screen from the grid's corner.
    pub rect: [f32; 4],
    /// Which part of the image is shown, from 0 to 1.
    pub part: [f32; 4],
}

impl Grid {
    pub(super) fn set_pictures(&mut self, pictures: Vec<GridPicture>) {
        for index in 0..self.pictures.len().max(pictures.len()) {
            let (old, new) = (self.pictures.get(index), pictures.get(index));
            if old != new {
                let changed = old.into_iter().chain(new);
                self.damage
                    .extend(changed.map(|picture| Region::covering(picture.rect)));
            }
        }
        self.pictures = pictures;
    }

    pub(super) fn paint_pictures(&self, list: &mut DisplayList, placed: Placed, layer: GridLayer) {
        for picture in self.pictures.iter().filter(|shown| shown.layer == layer) {
            let (rect, [cos, sin]) = placed.fold(picture.rect);
            let quad = ImageQuad {
                rect,
                uv: picture.part,
                shape: [0.0, placed.opacity, cos, sin],
                tint: [-1.0; 4],
                shadow: [0.0; 4],
            };
            list.push_image(&picture.image, quad);
        }
    }
}
