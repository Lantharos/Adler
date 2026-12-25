mod surface;

use adler_text::{GlyphAtlas, PlacedGlyph, Rasterized};
use taffy::{Layout, NodeId};

use crate::damage::DamageTracker;
use crate::interaction::{Group, Pointer};
use crate::motion::{Affine, DropFrame, Motions, Pose, Tint, bounds};
use crate::scene::NodeData;
use crate::typography::ResolvedTypography;
use crate::{
    Color, DisplayList, Fit, GlassMaterial, GlyphQuad, Image, ImageQuad, Picture, PreviewArea,
    Quad, Region, Rounding, Scene, Shadow, Visual,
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
    pub(crate) height: f32,
    pub(crate) glass_material: GlassMaterial,
    pub(crate) list: DisplayList,
    pub(crate) popup: Option<DropFrame>,
    pub(crate) lifted: Option<(NodeId, Placement)>,
    pub(crate) lifted_lens: Option<usize>,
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
const UNSHADOWED: [f32; 4] = [0.0; 4];

fn reach(shadow: &Shadow) -> f32 {
    shadow.blur + shadow.spread
}

fn grown([x, y, width, height]: [f32; 4], by: f32, shift: (f32, f32)) -> [f32; 4] {
    [
        x + shift.0 - by,
        y + shift.1 - by,
        width + 2.0 * by,
        height + 2.0 * by,
    ]
}

impl Painter<'_> {
    fn image(
        &mut self,
        Picture { image, fit, .. }: &Picture,
        tint: Option<Color>,
        [x, y, width, height]: [f32; 4],
        radius: f32,
        shadow: Option<Shadow>,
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
                shadow: UNSHADOWED,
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
            Some(key) if data.motion.morph.is_none() => {
                let slide = self.motions.place(
                    key,
                    (rect[0], rect[1]),
                    data.motion.settle == crate::Spring::FOLLOW,
                    self.popup.is_none_or(|frame| frame.opacity >= 1.0),
                );
                Pose::new(
                    pose.x() + slide.x(),
                    pose.y() + slide.y(),
                    pose.scale(),
                    pose.rotate(),
                    pose.opacity() * slide.opacity(),
                )
            }
            _ => pose,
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
        let (folded_rect, folded_turn) = affine.fold(rect);
        let popup = self.popup.filter(|frame| frame.holder == id);
        if let Some(frame) = popup
            && !self.popup_surface(frame, &mut visual, &drawn)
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
            let [px, py, pw, ph] = bounds(folded_rect, folded_turn);
            let clip = self.list.clip;
            self.list.previews.push(PreviewArea {
                toplevel,
                rect: [px, py, pw, ph].map(|value| value.round() as i32),
                clip: (clip != Region::EVERYWHERE).then(|| area(self.logical(clip))),
                opacity: drawn.opacity,
            });
        }
        if data.states.variants.styled() {
            visual.background = self.motions.fade(id, Tint::Background, visual.background);
            visual.border.color = self.motions.fade(id, Tint::Border, visual.border.color);
        }
        if visible && let (Some(shadow), None) = (visual.shadow, morph) {
            let (shadow_rect, [cos, sin]) = drawn.affine.fold(pixels(
                grown(rect, shadow.spread + shadow.blur, (shadow.x, shadow.y)),
                scale,
            ));
            let magnify = scale * drawn.affine.scale();
            self.list.push_quad(Quad {
                rect: shadow_rect,
                color: drawn.fade(shadow.color),
                border_color: [0.0; 4],
                shape: [
                    (visual.radius + shadow.spread) * magnify,
                    -shadow.blur.max(0.5) * magnify,
                    cos,
                    sin,
                ],
            });
        }
        if visible && visual.is_visible() {
            let ((rect, [cos, sin]), magnify) = match morph {
                Some((shape, radius)) => {
                    visual.radius = radius;
                    ((pixels(shape, scale), folded_turn), scale)
                }
                None => (
                    drawn.affine.fold(pixels(rect, scale)),
                    scale * drawn.affine.scale(),
                ),
            };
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
            if visible {
                self.image(
                    picture,
                    tint,
                    rect,
                    visual.radius,
                    typography.icon_shadow,
                    &drawn,
                );
            }
        }

        if visible
            && let Some(ink) = &data.ink
            && let Some(canvas) = ink.canvas()
        {
            let (rect, [cos, sin]) = drawn.affine.fold(pixels(rect, scale));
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

        if visible
            && let Some(text_layout) = data.text.as_ref().and_then(|text| text.layout.as_ref())
        {
            let content = (
                x + layout.padding.left + layout.border.left,
                y + layout.padding.top + layout.border.top,
            );
            let (content, scale, glyph_transform) = if self
                .popup
                .is_some_and(|frame| frame.content == affine && affine.scale() > 1.0)
            {
                let (x, y) = affine.apply(content);
                let stretch = affine.scale();
                (
                    (x / stretch, y / stretch),
                    scale * stretch,
                    Affine::IDENTITY,
                )
            } else {
                (content, scale, drawn.affine)
            };
            let list = &mut self.list;
            let color = drawn.fade(typography.color);
            let emit_foreground = |list: &mut DisplayList, placed: PlacedGlyph| match placed.glyph {
                Rasterized::Mask(glyph) => {
                    let size = [glyph.width as f32, glyph.height as f32];
                    let (rect, [cos, sin]) =
                        glyph_transform.fold([placed.x, placed.y, size[0], size[1]]);
                    list.push_glyph(GlyphQuad {
                        rect,
                        uv: [glyph.u as f32, glyph.v as f32, size[0], size[1]],
                        color,
                        turn: [cos, sin, 0.0, 0.0],
                    });
                }
                Rasterized::Color(glyph) => {
                    let [width, height] = glyph.size;
                    let (rect, [cos, sin]) =
                        glyph_transform.fold([placed.x, placed.y, width, height]);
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
                            shadow: UNSHADOWED,
                        },
                    );
                }
            };
            if let Some(shadow) = typography.text_shadow {
                let shadow_color = drawn.fade(shadow.color);
                let by = (reach(&shadow) * scale).ceil();
                let shift = (shadow.x * scale, shadow.y * scale);
                let blur = [shadow.blur * scale, shadow.spread * scale];
                let mut placed_glyphs = Vec::new();
                text_layout.glyphs(content, scale, self.atlas, |placed| {
                    if let Rasterized::Mask(glyph) = placed.glyph {
                        let size = [glyph.width as f32, glyph.height as f32];
                        let (rect, [cos, sin]) = glyph_transform.fold(grown(
                            [placed.x, placed.y, size[0], size[1]],
                            by,
                            shift,
                        ));
                        list.push_glyph(GlyphQuad {
                            rect,
                            uv: grown(
                                [glyph.u as f32, glyph.v as f32, size[0], size[1]],
                                by,
                                (0.0, 0.0),
                            ),
                            color: shadow_color,
                            turn: [cos, sin, blur[0], blur[1]],
                        });
                    }
                    placed_glyphs.push(placed);
                });
                for placed in placed_glyphs {
                    emit_foreground(list, placed);
                }
            } else {
                text_layout.glyphs(content, scale, self.atlas, |placed| {
                    emit_foreground(list, placed);
                });
            }
        }
        self.damage.record(id, mark, &mut self.list);

        if popup.is_some_and(|frame| frame.opacity == 0.0) {
            return;
        }
        let inner = Placement {
            origin: (x, y),
            affine: popup.map_or(affine, |frame| affine.then(frame.content)),
            opacity: drawn.opacity * popup.map_or(1.0, |frame| frame.opacity),
            group,
            typography,
        };
        let (outer, outer_rounding) = (self.list.clip, self.list.rounding);
        if let Some(frame) = popup {
            let pane = pixels(frame.rect, scale);
            self.list.clip = outer.intersect(Region::covering(pane));
            self.list.rounding = Rounding {
                rect: pane,
                shape: [frame.radius * scale, 0.0, 1.0, 0.0],
                ..outer_rounding
            };
        } else if clips(scene, id) {
            let (folded, [cos, sin]) = drawn.affine.fold(pixels(rect, scale));
            self.list.clip = outer.intersect(Region::covering(bounds(folded, [cos, sin])));
            if visual.radius > 0.0 && !self.at_popup_corner() {
                self.list.rounding = Rounding {
                    rect: folded,
                    shape: [visual.radius * scale * drawn.affine.scale(), 0.0, cos, sin],
                    ..outer_rounding
                };
            }
            if visual.scroll_fade != [0.0; 2] {
                let [top, bottom] = visual.scroll_fade.map(|length| {
                    (length * scale * drawn.affine.scale()).clamp(0.0, folded[3] * 0.5)
                });
                self.list.rounding.fade = [folded[1], folded[1] + folded[3], top, bottom];
            }
        }
        self.children(id, inner, popup.is_some());
        self.list.clip = outer;
        self.list.rounding = outer_rounding;
    }
}

impl Painter<'_> {
    fn shows(&self, logical: [f32; 4]) -> bool {
        self.list.clip == Region::EVERYWHERE
            || !Region::covering(logical.map(|value| value * self.scale))
                .intersect(self.list.clip)
                .is_empty()
    }

    fn logical(&self, clip: Region) -> Region {
        Region::new(
            (clip.x0 as f32 / self.scale).floor() as i32,
            (clip.y0 as f32 / self.scale).floor() as i32,
            (clip.x1 as f32 / self.scale).ceil() as i32,
            (clip.y1 as f32 / self.scale).ceil() as i32,
        )
    }
}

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

fn spread_of(shadow: &Shadow) -> f32 {
    reach(shadow) + shadow.x.abs().max(shadow.y.abs())
}

fn area(region: Region) -> [i32; 4] {
    [
        region.x0,
        region.y0,
        region.x1 - region.x0,
        region.y1 - region.y0,
    ]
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
