use super::Painter;
use crate::motion::DropFrame;
use crate::{Node, PopupJoin, Quad, Side};

impl Painter<'_> {
    pub(super) fn popup_join(&self, frame: DropFrame, quad: &mut Quad) -> Option<PopupJoin> {
        let join = frame.bridge?;
        let root = &self.scene.roots[&self.scene.top(frame.holder)];
        let origin = root.fluid.as_ref()?.origin;
        let owner = root.owner?;
        let anchor = self.scene.rect(Node(owner))?;
        let cross = usize::from(matches!(join.side, Side::Left | Side::Right));
        let axis = 1 - cross;
        let sign = if matches!(join.side, Side::Left | Side::Top) {
            -1.0
        } else {
            1.0
        };
        let near = |rect: [f32; 4]| rect[axis] + if sign < 0.0 { rect[axis + 2] } else { 0.0 };
        let mut base = anchor;
        let visual = &self.scene.tree.get_node_context(owner)?.visual;
        let mut radius = self.scene.rounded(visual, visual.radius);
        let parent = &self.scene.roots[&self.scene.top(owner)];
        if join.tip.is_none()
            && let Some(menu) = parent.fluid.as_ref().and_then(|fluid| fluid.shown)
            && (0.0..=root.popup?.gap).contains(&((near(anchor) - near(menu.rect)) * sign))
        {
            base = menu.rect;
            radius = menu.radius;
        }
        let end = if join.tip.is_some() {
            anchor[axis]
        } else {
            near(base)
        };
        let panel = quad.rect;
        let scale = self.scale;
        let edge = panel[axis] + if sign > 0.0 { panel[axis + 2] } else { 0.0 };
        let depth = (((end - origin[axis]) * scale).round() - edge) * sign;
        if depth <= 0.0 {
            return None;
        }
        let center = join.center * scale;
        let half = base[cross + 2] * 0.5;
        let (landing, span) = match join.tip {
            Some(tip) => (tip * scale, -1.0),
            None => ((base[cross] + half - origin[cross]) * scale, half * scale),
        };
        let mut direction = [0.0; 2];
        direction[axis] = sign;
        let reach = depth + (2.0 * scale).ceil();
        if sign < 0.0 {
            quad.rect[axis] -= reach;
        }
        quad.rect[axis + 2] += reach;
        quad.shape[0] = -1.0 - quad.shape[0];
        Some(PopupJoin {
            base: [radius * scale, base[axis + 2] * 0.5 * scale, scale, reach],
            bridge: [direction[0], direction[1], center, join.width * scale * 0.5],
            landing: [depth, landing - center, span, join.progress.abs()],
        })
    }
}
