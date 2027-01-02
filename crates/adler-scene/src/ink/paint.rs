use super::Ink;
use crate::paint::{Drawn, Painter, UNSHADOWED, UNTINTED, pixels};
use crate::{ImageQuad, Region};

impl Painter<'_> {
    pub(crate) fn ink(&mut self, ink: &Ink, rect: [f32; 4], drawn: &Drawn) {
        let Some(canvas) = ink.canvas() else {
            return;
        };
        let (rect, [cos, sin]) = drawn.affine.fold(pixels(rect, self.scale));
        self.list.push_canvas(
            canvas,
            ImageQuad {
                rect,
                uv: [0.0, 0.0, 1.0, 1.0],
                shape: [0.0, drawn.opacity, cos, sin],
                tint: UNTINTED,
                shadow: UNSHADOWED,
            },
        );
        let changed = ink.damage;
        if !changed.is_empty() {
            let (left, top) = (rect[0] as i32, rect[1] as i32);
            self.list.damage.push(Region::new(
                changed.x0 + left,
                changed.y0 + top,
                changed.x1 + left,
                changed.y1 + top,
            ));
        }
    }
}
