use adler_text::{PlacedGlyph, Rasterized};
use taffy::{Layout, NodeId};

use super::{Drawn, Painter, UNSHADOWED, UNTINTED, grown, reach};
use crate::element::ResolvedTypography;
use crate::motion::Affine;
use crate::scene::Text;
use crate::{DisplayList, GlyphQuad, Image, ImageQuad};

impl Painter<'_> {
    pub(super) fn text(
        &mut self,
        id: NodeId,
        text: &Text,
        typography: &ResolvedTypography,
        ((x, y), layout): ((f32, f32), &Layout),
        affine: Affine,
        drawn: &Drawn,
    ) {
        let Some(text_layout) = &text.layout else {
            return;
        };
        let scale = self.scale;
        let content = (
            x + layout.padding.left + layout.border.left + text.offset[0],
            y + layout.padding.top + layout.border.top + text.offset[1],
        );
        let grows_with_popup = self
            .popup
            .is_some_and(|frame| frame.content == affine && affine.scale() > 1.0);
        let (content, scale, glyph_transform) = if grows_with_popup {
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
        self.selected(
            id,
            content,
            scale,
            &Drawn {
                affine: glyph_transform,
                opacity: drawn.opacity,
            },
        );
        let list = &mut self.list;
        let color = drawn.fade(typography.color);
        let colors: Vec<_> = text
            .colors
            .iter()
            .map(|own| own.map_or(color, |own| drawn.fade(own)))
            .collect();
        let emit_foreground = |list: &mut DisplayList, placed: PlacedGlyph| match placed.glyph {
            Rasterized::Mask(glyph) => {
                let size = [glyph.width as f32, glyph.height as f32];
                let (rect, [cos, sin]) =
                    glyph_transform.fold([placed.x, placed.y, size[0], size[1]]);
                list.push_glyph(GlyphQuad {
                    rect,
                    uv: [glyph.u as f32, glyph.v as f32, size[0], size[1]],
                    color: placed.span.map_or(color, |span| colors[span]),
                    turn: [cos, sin, 0.0, 0.0],
                });
            }
            Rasterized::Color(glyph) => {
                let [width, height] = glyph.size;
                let (rect, [cos, sin]) = glyph_transform.fold([placed.x, placed.y, width, height]);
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
}
