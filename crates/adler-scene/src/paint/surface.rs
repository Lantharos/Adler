use super::{Drawn, Painter, Placement, area, pixels};
use crate::motion::{DropFrame, MorphEdge};
use crate::{GlassArea, LensArea, Quad, Region, Visual};
use taffy::{NodeId, TraversePartialTree};

impl Painter<'_> {
    pub(super) fn children(&mut self, id: NodeId, inner: Placement, panel: bool) {
        let tree = &self.scene.tree;
        if panel {
            let dragged = self.scene.drag.as_ref().or(self.scene.other.drag.as_ref());
            if let Some(drag) = dragged
                && tree.get_node_context(drag.node).is_some_and(|data| {
                    data.motion.settle == crate::Spring::FOLLOW && data.motion.layout_id.is_some()
                })
            {
                self.motions.lifted = Some(drag.node);
            }
        }
        let first = self.list.batches.len();
        for index in 0..tree.child_count(id) {
            let child = tree.get_child_id(id, index);
            if self.motions.lifted == Some(child) {
                self.lifted = Some((child, inner));
            } else {
                self.node(child, inner);
            }
        }
        if panel {
            self.motions.lifted = None;
            if let Some((child, placement)) = self.lifted.take() {
                self.lifted_lens = Some(first);
                self.node(child, placement);
                self.lifted_lens = None;
                let motion = &tree.get_node_context(child).expect("painted child").motion;
                if motion.settle == crate::Spring::FOLLOW
                    || motion
                        .layout_id
                        .as_ref()
                        .is_some_and(|key| self.motions.sliding(key))
                {
                    self.motions.lifted = Some(child);
                }
            }
        }
    }

    pub(super) fn at_popup_corner(&self) -> bool {
        let Some(frame) = self.popup else {
            return false;
        };
        let [x, y, width, height] = pixels(frame.rect, self.scale);
        let inset = frame.radius * self.scale;
        let clip = self.list.clip;
        (clip.x0 as f32 <= x + inset || clip.x1 as f32 >= x + width - inset)
            && (clip.y0 as f32 <= y + inset || clip.y1 as f32 >= y + height - inset)
    }

    pub(super) fn morphed(
        &mut self,
        id: NodeId,
        drawn: [f32; 4],
        radius: f32,
    ) -> Option<([f32; 4], f32)> {
        let motion = &self
            .scene
            .tree
            .get_node_context(id)
            .expect("every node carries its data")
            .motion;
        let (Some(edge), Some(key)) = (motion.morph, motion.layout_id.as_deref()) else {
            return None;
        };
        let base = match edge {
            MorphEdge::Top => 0.0,
            MorphEdge::Bottom => self.height,
        };
        let [x, y, width, height, radius] = self.motions.morph(
            key,
            id,
            [drawn[0], drawn[1] - base, drawn[2], drawn[3], radius],
            motion.settle,
        );
        Some(([x, y + base, width, height], radius))
    }

    pub(super) fn popup_surface(
        &mut self,
        frame: DropFrame,
        visual: &mut Visual,
        drawn: &Drawn,
    ) -> bool {
        let scale = self.scale;
        self.list.popup_input = Some(area(Region::covering(frame.rect)));
        if frame.rect[2] <= 0.0 || frame.rect[3] <= 0.0 {
            return false;
        }
        if let Some(join) = frame.bridge {
            if visual.glass {
                self.list.drop = Some(join.drop_area(frame.rect));
                let tint = join.tint();
                visual.background.a *= tint;
                visual.border.color.a *= tint;
                return true;
            }
            let (rect, turn) = join.quad(frame.rect);
            let fill = visual.background;
            self.list.push_quad(Quad {
                rect: pixels(rect, scale),
                color: drawn.fade(fill.with_alpha(fill.a.max(0.24))),
                border_color: drawn.fade(visual.border.color.with_alpha(0.4)),
                shape: [-2.0 - join.progress, scale, turn[0], turn[1]],
            });
        }
        true
    }

    pub(super) fn material(
        &mut self,
        rect: [f32; 4],
        radius: f32,
        visual: &mut Visual,
        opacity: f32,
    ) {
        if visual.glass && opacity > 0.0 {
            self.list.glass_opacity = self.list.glass_opacity.max(opacity);
            self.list.glass.push(GlassArea {
                rect: rect.map(|p| p.round() as i32),
                radius: radius.round() as i32,
                shade: visual.glass_shade,
                scheme: visual.glass_scheme,
            });
            visual.background = visual
                .background
                .with_alpha(visual.background.a * self.glass_material.tint());
        }
        if visual.lens {
            if let Some(first) = self.lifted_lens.take() {
                let cutout = pixels(rect, self.scale);
                for batch in &mut self.list.batches[first..] {
                    batch.rounding.cutout = cutout;
                    batch.rounding.shape[1] = radius * self.scale;
                }
            }
            self.lens(rect, radius, opacity);
        }
    }

    pub(super) fn lens(&mut self, [x, y, width, height]: [f32; 4], radius: f32, strength: f32) {
        let rect = Region::covering([x, y, width, height]);
        let shown = rect.intersect(self.logical(self.list.clip));
        if shown.is_empty() || strength <= 0.0 {
            return;
        }
        self.list.lenses.push(LensArea {
            rect: area(rect),
            radius: radius.round() as i32,
            clip: area(shown),
            strength,
        });
    }
}
