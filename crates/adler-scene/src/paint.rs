use adler_text::GlyphAtlas;
use taffy::NodeId;

use crate::damage::DamageTracker;
use crate::{DisplayList, GlyphQuad, Quad, Scene};

pub(crate) fn node(
    scene: &Scene,
    id: NodeId,
    origin: (f32, f32),
    scale: f32,
    atlas: &mut GlyphAtlas,
    damage: &mut DamageTracker,
    list: &mut DisplayList,
) {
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

    let mark = DamageTracker::mark(list);
    let visual = scene.effective_visual(id);
    if visual.is_visible() {
        let left = (x * scale).round();
        let top = (y * scale).round();
        let right = ((x + layout.size.width) * scale).round();
        let bottom = ((y + layout.size.height) * scale).round();
        list.push_quad(Quad {
            rect: [left, top, right - left, bottom - top],
            color: visual.background.premultiplied(),
            border_color: visual.border.color.premultiplied(),
            shape: [visual.radius * scale, visual.border.width * scale, 0.0, 0.0],
        });
    }

    if let Some(text) = &data.text
        && let Some(text_layout) = &text.layout
    {
        let content = (
            x + layout.padding.left + layout.border.left,
            y + layout.padding.top + layout.border.top,
        );
        let color = text.color.premultiplied();
        text_layout.glyphs(content, scale, atlas, |placed| {
            list.push_glyph(GlyphQuad {
                rect: [
                    placed.x,
                    placed.y,
                    placed.glyph.width as f32,
                    placed.glyph.height as f32,
                ],
                uv: [
                    placed.glyph.u as f32,
                    placed.glyph.v as f32,
                    placed.glyph.width as f32,
                    placed.glyph.height as f32,
                ],
                color,
            });
        });
    }

    damage.record(id, mark, list);

    for &child in scene
        .tree
        .children(id)
        .expect("node belongs to this scene")
        .iter()
    {
        node(scene, child, (x, y), scale, atlas, damage, list);
    }
}
