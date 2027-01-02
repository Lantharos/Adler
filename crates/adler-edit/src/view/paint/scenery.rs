use std::hash::{BuildHasher, Hash, Hasher};
use std::ops::Range;

use foldhash::fast::FixedState;

use crate::document::Inner;
use crate::view::View;
use crate::view::layout::lines::Desk;
use crate::writing::Pair;

/// Colors and matches are looked for in this much text at most, where lines are very long.
const MOST_LOOKED_AT: usize = 512 * 1024;
/// How far accents and tails may reach out of their row, as a part of its height.
const REACH: f32 = 0.25;

/// A filled rectangle, in pixels of the screen from the top left of the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Patch {
    pub(crate) rect: [f32; 4],
    pub(crate) color: [f32; 4],
    pub(crate) radius: f32,
}

/// A piece of what is on screen: a part of a line that wraps, or a whole line that doesn't.
pub(crate) struct Block {
    pub(crate) line: usize,
    /// The parts of the line that show in it.
    pub(crate) parts: Range<usize>,
    pub(crate) top: f32,
    pub(crate) rows: usize,
    pub(crate) under: Vec<Patch>,
    pub(crate) over: Vec<Patch>,
    /// Whether the line starts here, and so has its number here.
    pub(crate) starts: bool,
    /// Whether the main caret is in the line.
    pub(crate) current: bool,
    /// Whether the line is folded, if it can be.
    pub(crate) fold: Option<bool>,
}

/// What a block looked like, and where it was.
#[derive(Clone, Copy, PartialEq)]
struct Print {
    top: f32,
    height: f32,
    look: u64,
}

/// Everything on screen, and what of it is new.
#[derive(Default)]
pub(crate) struct Scenery {
    pub(crate) blocks: Vec<Block>,
    /// Where the carets are that can be seen, and the main one among them.
    pub(crate) carets: Vec<[f32; 4]>,
    pub(crate) main: Option<[f32; 4]>,
    /// The carets as they are drawn, which are none for half of their blinking.
    pub(crate) lit: Vec<[f32; 4]>,
    /// What looks different from the last frame.
    pub(crate) changes: Vec<[f32; 4]>,
    /// Whether everything does.
    pub(crate) whole: bool,
    prints: Vec<Print>,
    /// The brackets at the caret, for a revision and a place.
    pub(crate) pair: Option<((u64, usize), Option<Pair>)>,
}

impl View {
    /// Lays out what is on screen, and finds out what is behind and around it.
    pub(crate) fn set_scene(&mut self, desk: &mut Desk) {
        let mut blocks: Vec<Block> = Vec::new();
        let mut at = Some((self.anchor.line, self.anchor.part));
        let mut top = -self.anchor.offset.round();
        while let Some((line, part)) = at.filter(|_| top < self.metrics.height) {
            let parts = self.parts_on_screen(desk, line, part);
            let here = self.lines.get(line);
            let rows = if self.look.wrap {
                here.parts[part].rows
            } else {
                1
            };
            if !self.look.wrap {
                self.widest = self.widest.max(here.width());
            }
            blocks.push(Block {
                line,
                parts,
                top,
                rows,
                under: Vec::new(),
                over: Vec::new(),
                starts: !self.look.wrap || part == 0,
                current: false,
                fold: None,
            });
            top += rows as f32 * self.metrics.row;
            at = self.below(desk.inner, line, part);
        }
        let at_end = at.is_none() && top <= self.metrics.height;
        let (first, last) = (&blocks[0], &blocks[blocks.len() - 1]);
        let margin = (self.metrics.height / self.metrics.row) as usize + 1;
        let end = last.line + self.lines.get(last.line).count;
        let kept = first.line.saturating_sub(margin)..end + margin;
        let shown = self.text_of(desk.inner, first).start..self.text_of(desk.inner, last).end;
        let looked = shown.start..shown.end.min(shown.start + MOST_LOOKED_AT);
        let inner = &mut *desk.inner;
        inner.runs.want(&looked, inner.text.len());
        inner.spelling.want(&looked, inner.revision, &inner.text);
        let marked = self.marked(inner, &looked);
        for block in &mut blocks {
            self.tint(inner, block);
            self.decorate(inner, block, &marked);
        }
        self.scenery.blocks = blocks;
        self.place_carets(desk, &shown);
        self.lines.keep(kept);
        self.note_scrolled(desk.inner, at_end);
        self.compare();
    }

    /// Lays out the parts of a block that can be seen.
    fn parts_on_screen(&mut self, desk: &mut Desk, line: usize, part: usize) -> Range<usize> {
        self.load(desk.inner, line);
        if self.look.wrap || self.lines.get(line).parts.len() == 1 {
            self.shape(desk, line, part);
            return part..part + 1;
        }
        let scale = self.metrics.scale;
        let (from, room) = (self.left / scale, self.metrics.width / scale);
        let (mut left, mut first, mut part) = (0.0, None, 0);
        while part < self.lines.get(line).parts.len() && left < from + room {
            if left + self.lines.get(line).parts[part].width > from {
                self.shape(desk, line, part);
                first.get_or_insert(part);
            }
            left += self.lines.get(line).parts[part].width;
            part += 1;
        }
        let seen = first.unwrap_or(part)..part;
        self.forget_parts(line, seen.clone());
        seen
    }

    /// The text a block shows.
    pub(crate) fn text_of(&self, inner: &Inner, block: &Block) -> Range<usize> {
        let start = inner.text.line_start(block.line);
        let parts = &self.lines.get(block.line).parts[block.parts.clone()];
        match (parts.first(), parts.last()) {
            (Some(first), Some(last)) => start + first.range.start..start + last.range.end,
            _ => start..start,
        }
    }

    /// Where the text of a part starts from the left of the view.
    pub(crate) fn text_left(&self, line: usize, part: usize) -> f32 {
        let before = if self.look.wrap {
            0.0
        } else {
            self.lines.get(line).left(part)
        };
        self.metrics.left() + (before * self.metrics.scale).round() - self.left
    }

    /// Finds out which blocks look different from the last frame.
    fn compare(&mut self) {
        let now: Vec<Print> = self
            .scenery
            .blocks
            .iter()
            .map(|block| Print {
                top: block.top,
                height: block.rows as f32 * self.metrics.row,
                look: self.print(block),
            })
            .collect();
        let before = std::mem::replace(&mut self.scenery.prints, now);
        let Self {
            scenery, metrics, ..
        } = self;
        if std::mem::take(&mut scenery.whole) {
            scenery.changes = vec![[0.0, 0.0, metrics.width, metrics.height]];
            return;
        }
        let reach = (metrics.row * REACH).ceil();
        let mut differing = |one: &[Print], other: &[Print]| {
            let new = one.iter().filter(|print| !other.contains(print));
            scenery.changes.extend(new.map(|print| {
                let height = print.height + 2.0 * reach;
                [0.0, print.top - reach, metrics.width, height]
            }));
        };
        differing(&before, &scenery.prints);
        differing(&scenery.prints, &before);
    }

    /// A number that is another one when a block looks different.
    fn print(&self, block: &Block) -> u64 {
        let mut hasher = FixedState::default().build_hasher();
        let bits = |values: [f32; 4]| values.map(f32::to_bits);
        for part in block.parts.clone() {
            let shown = self.shown(block.line, part);
            (shown.stamp, self.text_left(block.line, part).to_bits()).hash(&mut hasher);
            bits(shown.tints.most).hash(&mut hasher);
            for (range, color) in &shown.tints.others {
                (range, bits(*color)).hash(&mut hasher);
            }
        }
        for patch in block.under.iter().chain(&block.over) {
            (bits(patch.rect), bits(patch.color)).hash(&mut hasher);
        }
        let number = self
            .look
            .line_numbers
            .then_some((block.line, block.current));
        number.filter(|_| block.starts).hash(&mut hasher);
        self.arrow(block).hash(&mut hasher);
        hasher.finish()
    }
}
