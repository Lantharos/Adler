use taffy::NodeId;

use super::{Drawn, Painter, UNTINTED, grown, pixels, reach};
use crate::motion::{Affine, bounds};
use crate::{Color, Fit, GlassMaterial, Image, ImageQuad, Picture, Shadow, Source};

const GLASS_ICON_CORNER: f32 = 0.225;
const UNNOTICED_STRETCH: f32 = 1.1;

impl Painter<'_> {
    pub(super) fn picture(
        &mut self,
        id: NodeId,
        picture: &Picture,
        (tint, radius, shadow): (Option<Color>, f32, Option<Shadow>),
        rect: [f32; 4],
        affine: Affine,
        drawn: &Drawn,
    ) {
        let Some(image) = self.pixels_of(id, picture, rect, drawn) else {
            return;
        };
        let natural = [image.width as f32, image.height as f32];
        let (shown, uv) = fitted(natural, picture.fit, rect);
        if self.glass_material == GlassMaterial::Rina && picture.is_glass() {
            let (shape, turn) = affine.fold(shown);
            let radius = shape[2] * GLASS_ICON_CORNER;
            self.lens(bounds(shape, turn), radius, drawn.opacity);
        }
        let look = (tint, picture.pixelated);
        self.image(&image, (shown, uv), look, radius, shadow, drawn);
    }

    fn pixels_of(
        &mut self,
        id: NodeId,
        Picture { source, fit, .. }: &Picture,
        [_, _, width, height]: [f32; 4],
        drawn: &Drawn,
    ) -> Option<Image> {
        let source = match source {
            Source::Pixels(image) => return Some(image.clone()),
            Source::Stored(source) => source,
        };
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let stretch = Some(drawn.affine.scale())
            .filter(|&stretch| stretch > UNNOTICED_STRETCH)
            .unwrap_or(1.0);
        let size = [width, height].map(|side| side * self.scale * stretch);
        let shown = self.shown.entry(id).or_default();
        self.pictures.show(shown, source, *fit, size)
    }

    fn image(
        &mut self,
        image: &Image,
        (rect, uv): ([f32; 4], [f32; 4]),
        (tint, pixelated): (Option<Color>, bool),
        radius: f32,
        shadow: Option<Shadow>,
        drawn: &Drawn,
    ) {
        let scale = self.scale;
        let tint = tint.map_or(UNTINTED, Color::premultiplied);
        let magnify = scale * drawn.affine.scale();
        if let Some(shadow) = shadow {
            let by = reach(&shadow);
            let per = [uv[2] / rect[2].max(1.0), uv[3] / rect[3].max(1.0)];
            let (spread, [cos, sin]) = drawn
                .affine
                .fold(pixels(grown(rect, by, (shadow.x, shadow.y)), scale));
            self.list.push_image(
                image,
                ImageQuad {
                    rect: spread,
                    uv: [
                        uv[0] - by * per[0],
                        uv[1] - by * per[1],
                        uv[2] + 2.0 * by * per[0],
                        uv[3] + 2.0 * by * per[1],
                    ],
                    shape: [0.0, drawn.opacity, cos, sin],
                    tint: shadow.color.premultiplied(),
                    shadow: [
                        shadow.blur * magnify,
                        shadow.spread * magnify,
                        by * magnify,
                        0.0,
                    ],
                },
            );
        }
        let (rect, [cos, sin]) = drawn.affine.fold(pixels(rect, scale));
        self.list.push_image(
            image,
            ImageQuad {
                rect,
                uv,
                shape: [radius * magnify, drawn.opacity, cos, sin],
                tint,
                shadow: [0.0, 0.0, 0.0, f32::from(pixelated)],
            },
        );
    }
}

pub(crate) fn fitted(
    [natural_width, natural_height]: [f32; 2],
    fit: Fit,
    [x, y, width, height]: [f32; 4],
) -> ([f32; 4], [f32; 4]) {
    let box_aspect = width / height.max(1.0);
    let image_aspect = natural_width / natural_height.max(1.0);
    match fit {
        Fit::Cover if image_aspect > box_aspect => {
            let visible = box_aspect / image_aspect;
            (
                [x, y, width, height],
                [(1.0 - visible) / 2.0, 0.0, visible, 1.0],
            )
        }
        Fit::Cover => {
            let visible = image_aspect / box_aspect;
            (
                [x, y, width, height],
                [0.0, (1.0 - visible) / 2.0, 1.0, visible],
            )
        }
        Fit::Contain if image_aspect > box_aspect => {
            let shown = width / image_aspect;
            (
                [x, y + (height - shown) / 2.0, width, shown],
                [0.0, 0.0, 1.0, 1.0],
            )
        }
        Fit::Contain => {
            let shown = height * image_aspect;
            (
                [x + (width - shown) / 2.0, y, shown, height],
                [0.0, 0.0, 1.0, 1.0],
            )
        }
    }
}
