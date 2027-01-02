use super::{Drawn, Painter, grown, pixels};
use crate::motion::DropFrame;
use crate::{Quad, Shadow, Side, Visual};

/// Where a shape is while it turns into another, and how round.
pub(super) type Morph = ([f32; 4], f32);

impl Painter<'_> {
    pub(super) fn shadow(&mut self, rect: [f32; 4], radius: f32, shadow: &Shadow, drawn: &Drawn) {
        let grown = grown(rect, shadow.spread + shadow.blur, (shadow.x, shadow.y));
        let (rect, [cos, sin]) = drawn.affine.fold(pixels(grown, self.scale));
        let magnify = self.scale * drawn.affine.scale();
        self.list.push_quad(Quad {
            rect,
            color: drawn.fade(shadow.color),
            border_color: [0.0; 4],
            shape: [
                (radius + shadow.spread) * magnify,
                -shadow.blur.max(0.5) * magnify,
                cos,
                sin,
            ],
        });
    }

    /// The background and border.
    pub(super) fn plate(
        &mut self,
        rect: [f32; 4],
        visual: &Visual,
        morph: Option<(Morph, [f32; 2])>,
        popup: Option<DropFrame>,
        drawn: &Drawn,
    ) {
        let scale = self.scale;
        let ((rect, [cos, sin]), radius, magnify) = match morph {
            Some(((shape, radius), turn)) => ((pixels(shape, scale), turn), radius, scale),
            None => (
                drawn.affine.fold(pixels(rect, scale)),
                visual.radius,
                scale * drawn.affine.scale(),
            ),
        };
        let (border, border_color) = match visual.background_fade {
            Some(side) => (0.0, outward(side)),
            None if visual.border.width > 0.0 => {
                (visual.border.width, drawn.fade(visual.border.color))
            }
            None => (0.0, [0.0; 4]),
        };
        let mut quad = Quad {
            rect,
            color: drawn.fade(visual.background),
            border_color,
            shape: [radius * magnify, border * magnify, cos, sin],
        };
        if !visual.glass
            && let Some(frame) = popup
        {
            self.list.join = self.popup_join(frame, &mut quad);
        }
        self.list.push_quad(quad);
    }
}

fn outward(side: Side) -> [f32; 4] {
    match side {
        Side::Top => [0.0, -1.0, 0.0, 0.0],
        Side::Right => [1.0, 0.0, 0.0, 0.0],
        Side::Bottom => [0.0, 1.0, 0.0, 0.0],
        Side::Left => [-1.0, 0.0, 0.0, 0.0],
    }
}
