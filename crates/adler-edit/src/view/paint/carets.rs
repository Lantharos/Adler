use std::ops::Range;

use crate::document::Caret;
use crate::view::View;
use crate::view::layout::lines::Desk;
use crate::view::paint::scenery::Scenery;

/// How wide a caret is, in pixels of the interface.
const WIDTH: f32 = 1.5;

impl View {
    /// Finds where the carets are that can be seen.
    pub(crate) fn place_carets(&mut self, desk: &mut Desk, shown: &Range<usize>) {
        self.scenery.carets.clear();
        self.scenery.main = None;
        let carets = desk.inner.carets.all();
        let first = carets.partition_point(|caret| caret.head < shown.start);
        let here: Vec<Caret> = carets[first..]
            .iter()
            .take_while(|caret| caret.head <= shown.end)
            .copied()
            .collect();
        let main = desk.inner.carets.main();
        for caret in here {
            let rect = self.caret_rect(desk, caret);
            if caret == main {
                self.scenery.main = rect;
            }
            self.scenery.carets.extend(rect);
        }
        if let Some(drop) = self.pointing.drop_place() {
            let rect = self.caret_rect(desk, drop);
            self.scenery.carets.extend(rect);
        }
    }

    /// Where a caret is drawn, if that is on screen.
    fn caret_rect(&mut self, desk: &mut Desk, caret: Caret) -> Option<[f32; 4]> {
        let (line, part, row, x) = self.locate(desk, caret);
        let wrap = self.look.wrap;
        let blocks = &self.scenery.blocks;
        let top = blocks
            .iter()
            .find(|block| block.line == line && (!wrap || block.parts.start == part))?
            .top;
        let metrics = &self.metrics;
        let width = (WIDTH * metrics.scale).round().max(1.0);
        let left = metrics.left() + x * metrics.scale - self.left - width * 0.5;
        // At the end of a full row there is no room left for it.
        let left = if wrap {
            left.min(metrics.width - width)
        } else {
            left
        };
        let top = top + row as f32 * metrics.row + metrics.baseline - metrics.ascent.round();
        let height = (metrics.ascent + metrics.descent).round();
        Some([left.round().max(0.0), top, width, height])
    }

    /// Settles which carets are drawn in the next frame.
    pub(crate) fn light_carets(&mut self) {
        self.relit = false;
        let lit = self.focused && self.lit || self.pointing.drop_place().is_some();
        let Scenery {
            carets,
            lit: drawn,
            changes,
            ..
        } = &mut self.scenery;
        let now = if lit { carets.as_slice() } else { &[] };
        if drawn != now {
            changes.append(drawn);
            changes.extend(now);
            drawn.extend(now);
        }
    }
}
