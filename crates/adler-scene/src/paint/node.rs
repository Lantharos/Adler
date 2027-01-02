use taffy::{Layout, NodeId};

use super::{Drawn, Painter, Placement, area, clips, grown, pixels, spread_of};
use crate::drawing;
use crate::element::ResolvedTypography;
use crate::grid::Placed;
use crate::motion::{Affine, DropFrame, Tint, bounds};
use crate::paint::DamageTracker;
use crate::scene::NodeData;
use crate::{Listen, PreviewArea, Region, Rounding, Visual};

impl Painter<'_> {
    pub(crate) fn node(&mut self, id: NodeId, placement: Placement) {
        let scene = self.scene;
        let scale = self.scale;
        let layout = scene
            .tree
            .layout(id)
            .expect("scene was laid out before painting");
        let x = placement.origin.0 + layout.location.x;
        let y = placement.origin.1 + layout.location.y;
        let [width, height] = match self.frame {
            Some((root, size)) if root == id => size,
            _ => [layout.size.width, layout.size.height],
        };
        let rect = [x, y, width, height];
        let data = scene
            .tree
            .get_node_context(id)
            .expect("every node carries its data");
        let typography = placement.typography.inherit(data.typography);
        let group = if data.states.variants.group {
            self.pointer.group(id, placement.group)
        } else {
            placement.group
        };

        let (mut visual, phase) = scene.effective_visual(id, placement.group, self.pointer.tap);
        visual.radius = scene.rounded(&visual, visual.radius);
        visual.background = scene.backed(&visual);
        let (pose, nudged) = self.pose(id, &visual, phase, rect, placement.nudged);
        let [origin_x, origin_y] = data.motion.origin;
        let local = Affine::around((x + rect[2] * origin_x, y + rect[3] * origin_y), pose);
        let affine = placement.affine.then(local);
        let popup = self.popup.filter(|frame| frame.holder == id);
        let drawn = Drawn {
            affine: affine.magnified(scale),
            opacity: placement.opacity * pose.opacity() * popup.map_or(1.0, |frame| frame.fade),
        };

        let mark = DamageTracker::mark(&self.list);
        let (folded_rect, folded_turn) = affine.fold(rect);
        if let Some(frame) = popup
            && !self.popup_surface(frame, &mut visual)
        {
            return;
        }
        let morph = popup
            .map(|frame| (frame.rect, frame.radius))
            .or_else(|| self.morphed(id, folded_rect, visual.radius * affine.scale()));
        let visible = popup.is_some() || {
            let shape = morph.map_or(folded_rect, |(shape, _)| shape);
            let spill = spill(&visual, data, &typography, layout) * affine.scale();
            self.shows(grown(bounds(shape, folded_turn), spill, (0.0, 0.0)))
        };
        if visible
            && data.states.listens.has(Listen::Visibility)
            && drawn.opacity > 0.0
            && width > 0.0
            && height > 0.0
            && self.shows(bounds(folded_rect, folded_turn))
        {
            self.visible.insert(id);
        }
        if visible && (visual.glass || visual.lens) {
            let (shape, radius) = morph.unwrap_or((folded_rect, visual.radius * affine.scale()));
            self.material(
                bounds(shape, folded_turn),
                radius,
                &mut visual,
                drawn.opacity,
            );
        }
        if visible && let Some(toplevel) = data.preview {
            self.preview(toplevel, bounds(folded_rect, folded_turn), drawn.opacity);
        }
        if data.states.variants.styled() {
            visual.background = self.motions.fade(id, Tint::Background, visual.background);
            visual.border.color = self.motions.fade(id, Tint::Border, visual.border.color);
        }
        if visible {
            if let (Some(shadow), None) = (&visual.shadow, morph) {
                self.shadow(rect, visual.radius, shadow, &drawn);
            }
            if visual.is_visible() {
                let morph = morph.map(|shape| (shape, folded_turn));
                self.plate(rect, &visual, morph, popup, &drawn);
                if let Some(((_, radius), _)) = morph {
                    visual.radius = radius;
                }
            }
            if let Some((ringed, color)) = scene.ring
                && ringed == id
            {
                self.ring(rect, &visual, color, &drawn);
            }
        }
        if let Some(picture) = &data.image {
            let tint = visual.tint.or(picture.tint).map(|tint| {
                if data.states.variants.styled() {
                    self.motions.fade(id, Tint::Image, tint)
                } else {
                    tint
                }
            });
            if visible {
                let look = (tint, visual.radius, typography.icon_shadow);
                self.picture(id, picture, look, rect, affine, &drawn);
            }
        }
        if visible {
            if let Some(view) = data.screen {
                self.screen(view.screen, rect, visual.radius, &drawn);
            }
            if let Some(ink) = &data.ink {
                self.ink(ink, rect, &drawn);
            }
            if let Some(graph) = &data.graph {
                let slide = self.motions.graph(id, graph, scene.reduced);
                graph.paint(
                    &mut self.list,
                    pixels(rect, scale),
                    drawn.affine,
                    (drawn.opacity, scale),
                    slide,
                );
            }
            if let Some(text) = &data.text {
                self.text(id, text, &typography, ((x, y), layout), affine, &drawn);
            }
        }
        let grid = data.grid.and_then(|view| scene.grids.get(&view.grid));
        let drawing = scene.drawings.get(&id);
        let placed = Placed {
            rect: pixels(rect, scale),
            affine: drawn.affine,
            opacity: drawn.opacity,
            scale,
        };
        let covered = (grid.is_some() || drawing.is_some()).then(|| {
            let (rect, turn) = placed.affine.fold(placed.rect);
            (bounds(rect, turn), placed.opacity)
        });
        self.damage.record(id, mark, covered, &mut self.list);
        if visible && let Some(grid) = grid {
            grid.paint(&mut self.list, placed);
        }
        if visible && let Some(drawing) = drawing {
            drawing::paint(&*drawing.borrow(), &mut self.list, placed);
        }

        if popup.is_some_and(|frame| frame.opacity == 0.0) {
            return;
        }
        let inner = Placement {
            origin: (x, y),
            affine: popup.map_or(affine, |frame| affine.then(frame.content)),
            nudged,
            opacity: drawn.opacity * popup.map_or(1.0, |frame| frame.opacity),
            group,
            typography,
        };
        let (outer, outer_rounding) = (self.list.clip, self.list.rounding);
        if let Some(frame) = popup {
            self.clip_to_popup(frame);
        } else if clips(scene, id) {
            self.clip_to(rect, &visual, &drawn);
        }
        self.children(id, inner, popup.is_some());
        self.list.clip = outer;
        self.list.rounding = outer_rounding;
    }

    fn preview(&mut self, toplevel: u32, rect: [f32; 4], opacity: f32) {
        let clip = self.list.clip;
        self.list.previews.push(PreviewArea {
            toplevel,
            rect: rect.map(|value| value.round() as i32),
            clip: (clip != Region::EVERYWHERE).then(|| area(self.logical(clip))),
            opacity,
        });
    }

    fn clip_to_popup(&mut self, frame: DropFrame) {
        let pane = pixels(frame.rect, self.scale);
        self.list.clip = self.list.clip.intersect(Region::covering(pane));
        self.list.rounding = Rounding {
            rect: pane,
            shape: [frame.radius * self.scale, 0.0, 1.0, 0.0],
            ..self.list.rounding
        };
    }

    fn clip_to(&mut self, rect: [f32; 4], visual: &Visual, drawn: &Drawn) {
        let magnify = self.scale * drawn.affine.scale();
        let (folded, [cos, sin]) = drawn.affine.fold(pixels(rect, self.scale));
        let clip = Region::covering(bounds(folded, [cos, sin]));
        self.list.clip = self.list.clip.intersect(clip);
        if visual.radius > 0.0 && !self.at_popup_corner() {
            self.list.rounding = Rounding {
                rect: folded,
                shape: [visual.radius * magnify, 0.0, cos, sin],
                ..self.list.rounding
            };
        }
        if visual.scroll_fade != [0.0; 2] {
            let [top, bottom] = visual
                .scroll_fade
                .map(|length| (length * magnify).clamp(0.0, folded[3] * 0.5));
            self.list.rounding.fade = [folded[1], folded[1] + folded[3], top, bottom];
        }
    }

    fn shows(&self, logical: [f32; 4]) -> bool {
        self.list.clip == Region::EVERYWHERE
            || !Region::covering(logical.map(|value| value * self.scale))
                .intersect(self.list.clip)
                .is_empty()
    }
}

/// How far a node draws past its edges.
fn spill(
    visual: &Visual,
    data: &NodeData,
    typography: &ResolvedTypography,
    layout: &Layout,
) -> f32 {
    let mut spill = visual.shadow.as_ref().map_or(0.0, spread_of);
    if data.image.is_some() {
        spill = spill.max(typography.icon_shadow.as_ref().map_or(0.0, spread_of));
    }
    if let Some(text) = data.text.as_ref().and_then(|text| text.layout.as_ref()) {
        let past = [
            text.width() - layout.content_box_width(),
            text.height() - layout.content_box_height(),
        ]
        .into_iter()
        .fold(0.0, f32::max);
        let shadow = typography.text_shadow.as_ref().map_or(0.0, spread_of);
        spill = spill.max(past + typography.style.size + shadow);
    }
    spill
}
