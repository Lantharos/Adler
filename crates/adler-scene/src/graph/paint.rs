use super::curve::pieces;
use super::{GraphLine, GraphView};
use crate::motion::{Affine, bounds};
use crate::{Curve, DisplayList, Region};

/// The soft edge around a line.
const EDGE: f32 = 1.0;

impl GraphView {
    /// Draws the lines `behind` steps before where they belong, with `most` at the top.
    pub(crate) fn paint(
        &self,
        list: &mut DisplayList,
        rect: [f32; 4],
        affine: Affine,
        (opacity, scale): (f32, f32),
        (behind, most): (f32, f32),
    ) {
        let outer = list.clip;
        let (shown, turn) = affine.fold(rect);
        list.clip = outer.intersect(Region::covering(bounds(shown, turn)));
        for line in self.lines.iter().rev() {
            self.line(list, line, rect, affine, (opacity, scale), (behind, most));
        }
        list.clip = outer;
    }

    fn line(
        &self,
        list: &mut DisplayList,
        line: &GraphLine,
        [left, top, width, height]: [f32; 4],
        affine: Affine,
        (opacity, scale): (f32, f32),
        (behind, most): (f32, f32),
    ) {
        let half = self.width * scale * 0.5;
        let inset = half + EDGE;
        let step = width / self.points.saturating_sub(1).max(1) as f32;
        let room = self.points as usize + behind.ceil() as usize + 1;
        let values = &line.values[line.values.len().saturating_sub(room)..];
        let heights: Vec<f32> = values
            .iter()
            .map(|value| {
                let share = value / most.max(f32::MIN_POSITIVE);
                if share.is_nan() {
                    share
                } else {
                    height - inset - share.clamp(0.0, 1.0) * (height - 2.0 * inset)
                }
            })
            .collect();
        let color = line.color.premultiplied().map(|channel| channel * opacity);
        let magnify = affine.scale();
        pieces(&heights, step, width + behind * step, |piece| {
            if piece.left >= width || piece.left + piece.width <= 0.0 {
                return;
            }
            let [high, low] = piece.reach(half + EDGE);
            let high = high.max(0.0);
            let low = if line.fill > 0.0 {
                height
            } else {
                low.min(height)
            };
            let (rect, [cos, sin]) =
                affine.fold([left + piece.left, top + high, piece.width, low - high]);
            list.push_curve(Curve {
                rect,
                heights: [
                    (piece.ends[0] - high) * magnify,
                    (piece.bend - high) * magnify,
                    (piece.ends[1] - high) * magnify,
                    half * magnify,
                ],
                color,
                shape: [line.fill, 0.0, cos, sin],
            });
        });
    }
}
