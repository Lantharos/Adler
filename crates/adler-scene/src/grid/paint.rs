use adler_text::CellMetrics;

use super::row::{block, opaque};
use super::{Grid, GridCaret, GridCursor, GridCursorShape, GridLayer};
use crate::motion::{Affine, bounds};
use crate::{DisplayList, Quad, Region};

const CURSOR_CORNER: f32 = 2.0;

/// How the pixels of a grid end up on a surface.
#[derive(Clone, Copy)]
pub(crate) struct Placed {
    pub(crate) rect: [f32; 4],
    pub(crate) affine: Affine,
    pub(crate) opacity: f32,
    pub(crate) scale: f32,
}

impl Placed {
    pub(super) fn fold(&self, [x, y, width, height]: [f32; 4]) -> ([f32; 4], [f32; 2]) {
        let [left, top, ..] = self.rect;
        self.affine
            .fold([left.round() + x, top.round() + y, width, height])
    }

    fn quad(&self, mut quad: Quad) -> Quad {
        let (rect, [cos, sin]) = self.fold(quad.rect);
        quad.rect = rect;
        quad.shape[2] = cos;
        quad.shape[3] = sin;
        quad.color = quad.color.map(|channel| channel * self.opacity);
        quad.border_color = quad.border_color.map(|channel| channel * self.opacity);
        quad
    }
}

impl Grid {
    pub(crate) fn paint(&self, list: &mut DisplayList, placed: Placed) {
        let Some(metrics) = self.metrics() else {
            return;
        };
        let [_, _, width, height] = placed.rect;
        let outer = list.clip;
        let (shown, turn) = placed.affine.fold(placed.rect);
        list.clip = outer.intersect(Region::covering(bounds(shown, turn)));
        for region in &self.damage {
            let area = region.intersect(Region::covering([0.0, 0.0, width, height]));
            let (rect, turn) = placed.fold([
                area.x0 as f32,
                area.y0 as f32,
                area.width() as f32,
                area.height() as f32,
            ]);
            let changed = Region::covering(bounds(rect, turn)).intersect(list.clip);
            if !changed.is_empty() {
                list.damage.push(changed);
            }
        }
        self.paint_pictures(list, placed, GridLayer::UnderBackgrounds);
        for quad in self.rows.iter().flat_map(|row| &row.backgrounds) {
            list.push_quad(placed.quad(*quad));
        }
        self.paint_pictures(list, placed, GridLayer::UnderText);
        let cursor = self.cursor.filter(|_| self.caret != GridCaret::Hidden);
        let block = cursor.filter(|cursor| {
            self.caret == GridCaret::Solid && cursor.shape == GridCursorShape::Block
        });
        if let Some(cursor) = block {
            list.push_quad(placed.quad(self.caret(cursor, metrics, placed.scale)));
        }
        for (index, row) in self.rows.iter().enumerate() {
            let under = block
                .filter(|cursor| usize::from(cursor.row) == index)
                .map(|cursor| (cursor.column, opaque(cursor.text)));
            for &(column, mut glyph) in &row.letters {
                let (rect, [cos, sin]) = placed.fold(glyph.rect);
                glyph.rect = rect;
                glyph.turn[0] = cos;
                glyph.turn[1] = sin;
                if let Some((at, color)) = under
                    && at == column
                {
                    glyph.color = color;
                }
                glyph.color = glyph.color.map(|channel| channel * placed.opacity);
                list.push_glyph(glyph);
            }
        }
        for quad in self.rows.iter().flat_map(|row| &row.lines) {
            list.push_quad(placed.quad(*quad));
        }
        for (image, mut quad) in self
            .rows
            .iter()
            .flat_map(|row| row.pictures.iter().cloned())
        {
            let (rect, [cos, sin]) = placed.fold(quad.rect);
            quad.rect = rect;
            quad.shape = [0.0, placed.opacity, cos, sin];
            list.push_image(&image, quad);
        }
        self.paint_pictures(list, placed, GridLayer::OverText);
        if let Some(cursor) = cursor
            && block.is_none()
        {
            list.push_quad(placed.quad(self.caret(cursor, metrics, placed.scale)));
        }
        list.clip = outer;
    }

    fn caret(&self, cursor: GridCursor, metrics: CellMetrics, scale: f32) -> Quad {
        let (width, height) = (metrics.width as f32, metrics.height as f32);
        let left = f32::from(cursor.column) * width;
        let top = f32::from(cursor.row) * height;
        let width = width * f32::from(cursor.cells);
        let color = opaque(cursor.color);
        let thick = (CURSOR_CORNER * scale).round().max(1.0);
        if self.caret == GridCaret::Hollow {
            let mut outline = block([left, top, width, height], [0.0; 4]);
            outline.border_color = color;
            outline.shape[0] = CURSOR_CORNER * scale;
            outline.shape[1] = metrics.stroke as f32;
            return outline;
        }
        match cursor.shape {
            GridCursorShape::Block => {
                let mut whole = block([left, top, width, height], color);
                whole.shape[0] = CURSOR_CORNER * scale;
                whole
            }
            GridCursorShape::Bar => block([left, top, thick, height], color),
            GridCursorShape::Underline => block([left, top + height - thick, width, thick], color),
        }
    }
}
