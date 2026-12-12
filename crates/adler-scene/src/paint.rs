use adler_text::GlyphAtlas;
use taffy::NodeId;

use crate::damage::DamageTracker;
use crate::typography::ResolvedTypography;
use crate::{Color, DisplayList, Fit, GlassArea, GlyphQuad, Image, ImageQuad, Quad, Scene};

pub(crate) struct Painter<'a> {
    pub(crate) scene: &'a Scene,
    pub(crate) scale: f32,
    pub(crate) atlas: &'a mut GlyphAtlas,
    pub(crate) damage: &'a mut DamageTracker,
    pub(crate) list: DisplayList,
}

impl Painter<'_> {
    fn image(&mut self, image: &Image, fit: Fit, [x, y, width, height]: [f32; 4], radius: f32) {
        let scale = self.scale;
        let box_aspect = width / height.max(1.0);
        let image_aspect = image.width as f32 / image.height.max(1) as f32;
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
                let drawn = width / image_aspect;
                (
                    [x, y + (height - drawn) / 2.0, width, drawn],
                    [0.0, 0.0, 1.0, 1.0],
                )
            }
            Fit::Contain => {
                let drawn = height * image_aspect;
                (
                    [x + (width - drawn) / 2.0, y, drawn, height],
                    [0.0, 0.0, 1.0, 1.0],
                )
            }
        };
        let left = (rect[0] * scale).round();
        let top = (rect[1] * scale).round();
        let right = ((rect[0] + rect[2]) * scale).round();
        let bottom = ((rect[1] + rect[3]) * scale).round();
        self.list.push_image(
            image,
            ImageQuad {
                rect: [left, top, right - left, bottom - top],
                uv,
                shape: [radius * scale, 0.0, 0.0, 0.0],
            },
        );
    }

    pub(crate) fn node(&mut self, id: NodeId, origin: (f32, f32), inherited: ResolvedTypography) {
        let scene = self.scene;
        let scale = self.scale;
        let layout = scene
            .tree
            .layout(id)
            .expect("scene was laid out before painting");
        let x = origin.0 + layout.location.x;
        let y = origin.1 + layout.location.y;
        let data = scene
            .tree
            .get_node_context(id)
            .expect("every node carries its data");
        let typography = inherited.inherit(data.typography);

        let mark = DamageTracker::mark(&self.list);
        let mut visual = scene.effective_visual(id);
        if visual.glass {
            self.list.glass.push(GlassArea {
                rect: [
                    x.round() as i32,
                    y.round() as i32,
                    layout.size.width.round() as i32,
                    layout.size.height.round() as i32,
                ],
                radius: visual.radius.round() as i32,
            });
            if !scene.glass_tint {
                visual.background = Color::default();
            }
        }
        if visual.is_visible() {
            let left = (x * scale).round();
            let top = (y * scale).round();
            let right = ((x + layout.size.width) * scale).round();
            let bottom = ((y + layout.size.height) * scale).round();
            self.list.push_quad(Quad {
                rect: [left, top, right - left, bottom - top],
                color: visual.background.premultiplied(),
                border_color: visual.border.color.premultiplied(),
                shape: [visual.radius * scale, visual.border.width * scale, 0.0, 0.0],
            });
        }

        if let Some((image, fit)) = &data.image {
            self.image(
                image,
                *fit,
                [x, y, layout.size.width, layout.size.height],
                visual.radius,
            );
        }

        if let Some(text_layout) = data.text.as_ref().and_then(|text| text.layout.as_ref()) {
            let content = (
                x + layout.padding.left + layout.border.left,
                y + layout.padding.top + layout.border.top,
            );
            let color = typography.color.premultiplied();
            let list = &mut self.list;
            text_layout.glyphs(content, scale, self.atlas, |placed| {
                let size = [placed.glyph.width as f32, placed.glyph.height as f32];
                list.push_glyph(GlyphQuad {
                    rect: [placed.x, placed.y, size[0], size[1]],
                    uv: [
                        placed.glyph.u as f32,
                        placed.glyph.v as f32,
                        size[0],
                        size[1],
                    ],
                    color,
                });
            });
        }
        self.damage.record(id, mark, &mut self.list);

        for &child in scene
            .tree
            .children(id)
            .expect("node belongs to this scene")
            .iter()
        {
            self.node(child, (x, y), typography);
        }
    }
}
