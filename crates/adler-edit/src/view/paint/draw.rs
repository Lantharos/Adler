use adler_scene::{Drawing, GlyphAtlas, Read, Room, Sketch, TextSystem};

use crate::view::View;
use crate::view::layout::line::{Ink, Letter, Shown};
use crate::view::layout::lines::Desk;
use crate::view::paint::gutter::Arrow;
use crate::view::paint::scenery::{Block, Patch};

fn patches(sketch: &mut Sketch, patches: &[Patch]) {
    for patch in patches {
        sketch.block(patch.rect, patch.color, patch.radius);
    }
}

impl View {
    fn letters(&self, sketch: &mut Sketch, letters: &[Letter], left: f32, top: f32) {
        let baseline = top + self.metrics.baseline;
        for letter in letters {
            let at = [
                left + letter.x,
                baseline + letter.row as f32 * self.metrics.row + letter.y,
            ];
            match &letter.ink {
                Ink::Mask(glyph) => sketch.glyph(at, glyph, letter.color),
                Ink::Picture(glyph) => sketch.picture(at, glyph),
            }
        }
    }

    fn text(&self, sketch: &mut Sketch, block: &Block) {
        for part in block.parts.clone() {
            let letters = self.shown(block.line, part).letters();
            self.letters(sketch, letters, self.text_left(block.line, part), block.top);
        }
    }

    /// Lays out what an empty document shows.
    fn show_placeholder(&mut self, desk: &mut Desk) {
        let wanted = desk.inner.text.is_empty()
            && desk.inner.composing.is_none()
            && !self.look.placeholder.is_empty();
        if wanted != self.placeholder.is_some() {
            self.scenery.whole = true;
            self.dirty = true;
            self.placeholder = self.room.filter(|_| wanted).map(|room| {
                let width = self.look.wrap.then(|| self.metrics.text_width());
                let text = &self.look.placeholder;
                Shown::plain(desk.system.flow(text, room.style, &[], width))
            });
        }
        if let Some(placeholder) = &mut self.placeholder {
            placeholder.set_tints(self.look.colors.placeholder.premultiplied(), Vec::new());
        }
    }
}

impl Drawing for View {
    fn show(&mut self, room: Room, system: &mut TextSystem) {
        let Some(document) = self.document.clone() else {
            return;
        };
        document.quietly(|inner| {
            self.measure(room, system, inner.text.lines());
            self.catch_up(inner);
            let mut desk = Desk { inner, system };
            self.scroll_along(&mut desk);
            self.show_placeholder(&mut desk);
            if self.dirty {
                self.settle_place(&mut desk);
                self.set_scene(&mut desk);
                self.number_lines(desk.system);
                self.catch_up(desk.inner);
                self.dirty = false;
            }
        });
        self.light_carets();
    }

    fn prepare(&mut self, atlas: &mut GlyphAtlas) {
        let scale = self.metrics.scale;
        for block in std::mem::take(&mut self.scenery.blocks) {
            for part in block.parts.clone() {
                let rows = self.lines.get(block.line).parts[part].rows;
                self.shown_mut(block.line, part)
                    .rasterize(rows, scale, atlas);
            }
            self.scenery.blocks.push(block);
        }
        for number in self.numbers.values_mut() {
            number.rasterize(1, scale, atlas);
        }
        if let Some(placeholder) = &mut self.placeholder {
            placeholder.rasterize(placeholder.flow.rows(), scale, atlas);
        }
        if self.look.folding {
            self.arrows = [Arrow::Closed, Arrow::Open].map(|arrow| arrow.rasterize(scale, atlas));
        }
    }

    fn paint(&self, sketch: &mut Sketch) {
        for &area in &self.scenery.changes {
            sketch.changed(area);
        }
        let metrics = &self.metrics;
        let (width, height) = (metrics.width - metrics.gutter, metrics.height);
        sketch.clip([metrics.gutter, 0.0, width, height]);
        for block in &self.scenery.blocks {
            patches(sketch, &block.under);
        }
        for block in &self.scenery.blocks {
            self.text(sketch, block);
            patches(sketch, &block.over);
        }
        if let (Some(placeholder), Some(first)) = (&self.placeholder, self.scenery.blocks.first()) {
            self.letters(sketch, placeholder.letters(), metrics.left(), first.top);
        }
        for &caret in &self.scenery.lit {
            sketch.block(caret, self.look.colors.caret.premultiplied(), 0.0);
        }
        if metrics.gutter > 0.0 {
            sketch.clip([0.0, 0.0, metrics.gutter, height]);
            for block in &self.scenery.blocks {
                if let Some((letters, left)) = self.number(block) {
                    self.letters(sketch, letters, left, block.top);
                }
                self.draw_arrow(sketch, block);
            }
        }
    }

    fn settle(&mut self) {
        self.scenery.changes.clear();
    }

    fn moves(&self) -> bool {
        self.pointing.scrolls_along()
    }

    fn caret(&self) -> Option<[f32; 4]> {
        let main = self.scenery.main?;
        Some(main.map(|side| side / self.metrics.scale))
    }

    fn read(&self) -> Read {
        self.read_out()
    }
}
