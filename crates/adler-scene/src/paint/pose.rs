use taffy::NodeId;

use super::Painter;
use crate::motion::{Phase, Pose, Spot};
use crate::{Spring, Visual};

const DEEPEST_PRESS: f32 = 0.96;
const PRESS_DEPTH: f32 = 4.0;

impl Painter<'_> {
    pub(super) fn pose(
        &mut self,
        id: NodeId,
        visual: &Visual,
        phase: Phase,
        rect: [f32; 4],
        nudged: (f32, f32),
    ) -> (Pose, (f32, f32)) {
        let data = self
            .scene
            .tree
            .get_node_context(id)
            .expect("every node carries its data");
        let squeeze = if visual.squeeze {
            pressed_scale(rect[2] * self.scale, self.scale)
        } else {
            1.0
        };
        let target = pose_of(visual, squeeze);
        let start = if self.damage.knows(id) {
            Some(Pose::REST)
        } else {
            data.states
                .variants
                .starting
                .map(|visual| pose_of(&visual, 1.0))
        };
        let mut pose = self.motions.node(id, target, phase, start, &data.motion);
        if pose == target {
            pose = pose.on_pixels(self.scale);
        }
        if let Some(jump) = &data.motion.jump {
            let [x, y] = self.motions.jump(jump);
            pose = pose.offset(x, y);
        }
        match &data.motion.layout_id {
            Some(key) if data.motion.morph.is_none() => {
                let within = self
                    .scene
                    .tree
                    .layout(id)
                    .expect("scene was laid out before painting")
                    .location;
                let spot = Spot {
                    holder: id,
                    within: (within.x, within.y),
                    position: (rect[0], rect[1]),
                };
                let (slide, nudge) = self.motions.place(
                    key,
                    spot,
                    nudged,
                    data.motion.settle == Spring::FOLLOW,
                    self.popup.is_none_or(|frame| frame.opacity >= 1.0),
                );
                let pose = Pose::new(
                    pose.x() + slide.x(),
                    pose.y() + slide.y(),
                    pose.scale(),
                    pose.rotate(),
                    pose.opacity() * slide.opacity(),
                );
                (pose, (nudged.0 + nudge.0, nudged.1 + nudge.1))
            }
            _ => (pose, nudged),
        }
    }
}

pub(crate) fn pose_of(visual: &Visual, squeeze: f32) -> Pose {
    let transform = visual.transform;
    Pose::new(
        transform.x,
        transform.y,
        transform.scale * squeeze,
        transform.rotate,
        visual.opacity,
    )
}

fn pressed_scale(width: f32, scale: f32) -> f32 {
    let pixels = width.round();
    let deepest = (pixels * (1.0 - DEEPEST_PRESS)).min(2.0 * PRESS_DEPTH * scale);
    let depth = 2.0 * (deepest / 2.0).round().max(1.0);
    if pixels <= depth {
        return 1.0;
    }
    (pixels - depth) / pixels
}
