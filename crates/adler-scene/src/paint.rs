use adler_text::{GlyphAtlas, Rasterized};
use taffy::NodeId;

use crate::damage::DamageTracker;
use crate::interaction::{Group, Pointer};
use crate::motion::{Affine, Motions, Pose, Tint, bounds};
use crate::typography::ResolvedTypography;
use crate::{
    Color, DisplayList, Fit, GlassArea, GlyphQuad, Image, ImageQuad, Picture, PreviewArea, Quad,
    Region, Rounding, Scene, Visual,
};

const DEEPEST_PRESS: f32 = 0.96;
const PRESS_DEPTH: f32 = 4.0;

pub(crate) struct Painter<'a> {
    pub(crate) scene: &'a Scene,
    pub(crate) scale: f32,
    pub(crate) atlas: &'a mut GlyphAtlas,
    pub(crate) damage: &'a mut DamageTracker,
    pub(crate) motions: &'a mut Motions,
    pub(crate) pointer: Pointer,
    pub(crate) frame: Option<(NodeId, [f32; 2])>,
    pub(crate) list: DisplayList,
}

#[derive(Clone, Copy)]
pub(crate) struct Placement {
    pub(crate) origin: (f32, f32),
    pub(crate) affine: Affine,
    pub(crate) opacity: f32,
    pub(crate) group: Group,
    pub(crate) typography: ResolvedTypography,
}

struct Drawn {
    affine: Affine,
    opacity: f32,
}

impl Drawn {
    fn fade(&self, color: Color) -> [f32; 4] {
        color.premultiplied().map(|channel| channel * self.opacity)
    }
}

const UNTINTED: [f32; 4] = [-1.0; 4];

impl Painter<'_> {
    fn image(
        &mut self,
        Picture { image, fit, .. }: &Picture,
        tint: Option<Color>,
        [x, y, width, height]: [f32; 4],
        radius: f32,
        drawn: &Drawn,
    ) {
        let scale = self.scale;
        let box_aspect = width / height.max(1.0);
        let image_aspect = image.width as f32 / image.height.max(1) as f32;
        let tint = tint.map_or(UNTINTED, Color::premultiplied);
        let (rect, uv) = match fit {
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
        };
        let (rect, [cos, sin]) = drawn.affine.fold(pixels(rect, scale));
        self.list.push_image(
            image,
            ImageQuad {
                rect,
                uv,
                shape: [
                    radius * scale * drawn.affine.scale(),
                    drawn.opacity,
                    cos,
                    sin,
                ],
                tint,
            },
        );
    }

    fn pose(
        &mut self,
        id: NodeId,
        visual: &Visual,
        phase: crate::motion::Phase,
        rect: [f32; 4],
    ) -> Pose {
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
        let pose = self.motions.node(id, target, phase, start, &data.motion);
        match &data.motion.layout_id {
            Some(key) => {
                let slide = self.motions.place(key, (rect[0], rect[1]));
                Pose::new(
                    pose.x() + slide.x(),
                    pose.y() + slide.y(),
                    pose.scale(),
                    pose.rotate(),
                    pose.opacity() * slide.opacity(),
                )
            }
            None => pose,
        }
    }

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

        let (mut visual, phase) = scene.effective_visual(id, placement.group);
        let pose = self.pose(id, &visual, phase, rect);
        let [origin_x, origin_y] = data.motion.origin;
        let local = Affine::around((x + rect[2] * origin_x, y + rect[3] * origin_y), pose);
        let affine = placement.affine.then(local);
        let drawn = Drawn {
            affine: affine.magnified(scale),
            opacity: placement.opacity * pose.opacity(),
        };

        let mark = DamageTracker::mark(&self.list);
        if visual.glass {
            let (folded, turn) = affine.fold(rect);
            let [gx, gy, gw, gh] = bounds(folded, turn);
            self.list.glass.push(GlassArea {
                rect: [
                    gx.round() as i32,
                    gy.round() as i32,
                    gw.round() as i32,
                    gh.round() as i32,
                ],
                radius: (visual.radius * affine.scale()).round() as i32,
            });
            if !scene.glass_tint {
                visual.background = Color::default();
            }
        }
        if let Some(toplevel) = data.preview {
            let (folded, turn) = affine.fold(rect);
            let [px, py, pw, ph] = bounds(folded, turn);
            self.list.previews.push(PreviewArea {
                toplevel,
                rect: [px, py, pw, ph].map(|value| value.round() as i32),
                opacity: drawn.opacity,
            });
        }
        if data.states.variants.styled() {
            visual.background = self.motions.fade(id, Tint::Background, visual.background);
            visual.border.color = self.motions.fade(id, Tint::Border, visual.border.color);
        }
        if visual.is_visible() {
            let (rect, [cos, sin]) = drawn.affine.fold(pixels(rect, scale));
            let magnify = scale * drawn.affine.scale();
            self.list.push_quad(Quad {
                rect,
                color: drawn.fade(visual.background),
                border_color: drawn.fade(visual.border.color),
                shape: [
                    visual.radius * magnify,
                    visual.border.width * magnify,
                    cos,
                    sin,
                ],
            });
        }

        if let Some(picture) = &data.image {
            let tint = visual.tint.or(picture.tint).map(|tint| {
                if data.states.variants.styled() {
                    self.motions.fade(id, Tint::Image, tint)
                } else {
                    tint
                }
            });
            self.image(picture, tint, rect, visual.radius, &drawn);
        }

        if let Some(text_layout) = data.text.as_ref().and_then(|text| text.layout.as_ref()) {
            let content = (
                x + layout.padding.left + layout.border.left,
                y + layout.padding.top + layout.border.top,
            );
            let color = drawn.fade(typography.color);
            let list = &mut self.list;
            text_layout.glyphs(content, scale, self.atlas, |placed| match placed.glyph {
                Rasterized::Mask(glyph) => {
                    let size = [glyph.width as f32, glyph.height as f32];
                    let (rect, [cos, sin]) =
                        drawn.affine.fold([placed.x, placed.y, size[0], size[1]]);
                    list.push_glyph(GlyphQuad {
                        rect,
                        uv: [glyph.u as f32, glyph.v as f32, size[0], size[1]],
                        color,
                        turn: [cos, sin, 0.0, 0.0],
                    });
                }
                Rasterized::Color(glyph) => {
                    let [width, height] = glyph.size;
                    let (rect, [cos, sin]) = drawn.affine.fold([placed.x, placed.y, width, height]);
                    let image = Image {
                        id: glyph.id,
                        width: glyph.width,
                        height: glyph.height,
                        pixels: glyph.pixels,
                    };
                    list.push_image(
                        &image,
                        ImageQuad {
                            rect,
                            uv: [0.0, 0.0, 1.0, 1.0],
                            shape: [0.0, drawn.opacity, cos, sin],
                            tint: UNTINTED,
                        },
                    );
                }
            });
        }
        self.damage.record(id, mark, &mut self.list);

        let inner = Placement {
            origin: (x, y),
            affine,
            opacity: drawn.opacity,
            group,
            typography,
        };
        let (outer, outer_rounding) = (self.list.clip, self.list.rounding);
        if clips(scene, id) {
            let (folded, [cos, sin]) = drawn.affine.fold(pixels(rect, scale));
            self.list.clip = outer.intersect(Region::covering(bounds(folded, [cos, sin])));
            if visual.radius > 0.0 {
                self.list.rounding = Rounding {
                    rect: folded,
                    shape: [visual.radius * scale * drawn.affine.scale(), 0.0, cos, sin],
                };
            }
        }
        for &child in scene
            .tree
            .children(id)
            .expect("node belongs to this scene")
            .iter()
        {
            self.node(child, inner);
        }
        self.list.clip = outer;
        self.list.rounding = outer_rounding;
    }
}

fn clips(scene: &Scene, id: NodeId) -> bool {
    scene
        .tree
        .style(id)
        .is_ok_and(|style| style.overflow.y != taffy::Overflow::Visible)
}

fn pose_of(visual: &Visual, squeeze: f32) -> Pose {
    let transform = visual.transform;
    Pose::new(
        transform.x,
        transform.y,
        transform.scale * squeeze,
        transform.rotate,
        visual.opacity,
    )
}

fn pixels([x, y, width, height]: [f32; 4], scale: f32) -> [f32; 4] {
    let left = (x * scale).round();
    let top = (y * scale).round();
    let right = ((x + width) * scale).round();
    let bottom = ((y + height) * scale).round();
    [left, top, right - left, bottom - top]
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
