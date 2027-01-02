use std::ops::Range;

use adler_scene::{AtlasGlyph, ColorGlyph, Flow, FlowPlace, GlyphAtlas, Rasterized};

/// Lines longer than this are laid out in parts, of which only those on screen count.
pub(crate) const LONG: usize = 4096;
pub(crate) const PART: usize = 2048;

/// Stands for folded lines.
pub(crate) const DOTS: &str = " ⋯ ";

/// A stretch of a part whose text on screen isn't the one in the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Swap {
    pub(crate) own: Range<usize>,
    pub(crate) shown: Range<usize>,
    pub(crate) kind: SwapKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SwapKind {
    Tab,
    /// A character that can't be seen by itself.
    Hidden,
    Fold,
    Composing,
}

/// Which place in the document a place on screen stands for. Both count from the start of the part.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Swaps(pub(crate) Vec<Swap>);

impl Swaps {
    /// Text that is being composed is behind its place in the document.
    pub(crate) fn to_shown(&self, own: usize) -> usize {
        let past = self.0.partition_point(|swap| swap.own.start < own);
        match past.checked_sub(1).map(|last| &self.0[last]) {
            Some(swap) if own < swap.own.end => swap.shown.start,
            Some(swap) => swap.shown.end + own - swap.own.end,
            None => own,
        }
    }

    pub(crate) fn to_own(&self, shown: usize) -> usize {
        let past = self.0.partition_point(|swap| swap.shown.start < shown);
        match past.checked_sub(1).map(|last| &self.0[last]) {
            Some(swap) if shown >= swap.shown.end => swap.own.end + shown - swap.shown.end,
            Some(swap) if (shown - swap.shown.start) * 2 < swap.shown.len() => swap.own.start,
            Some(swap) => swap.own.end,
            None => shown,
        }
    }
}

pub(crate) enum Ink {
    Mask(AtlasGlyph),
    Picture(ColorGlyph),
}

/// A glyph, from the left of its row and the baseline, in pixels of the screen.
pub(crate) struct Letter {
    /// The character it belongs to, in the text on screen.
    pub(crate) at: usize,
    pub(crate) row: usize,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) ink: Ink,
    pub(crate) color: [f32; 4],
}

/// A part of a line as it is on screen.
pub(crate) struct Shown {
    pub(crate) flow: Flow,
    pub(crate) swaps: Swaps,
    /// The runs in it that have another weight or slant, by which it was laid out.
    pub(crate) bends: Vec<(Range<usize>, u16)>,
    /// What an input method composes in it, and where.
    pub(crate) composed: Option<(usize, String)>,
    /// Tells this layout from every other.
    pub(crate) stamp: u64,
    /// The glyphs, for a state of the atlas.
    pub(crate) letters: Option<(u64, Vec<Letter>)>,
    pub(crate) tints: Tints,
}

/// The colors of a part: of most of it, and of ranges of the text on screen in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Tints {
    pub(crate) most: [f32; 4],
    pub(crate) others: Vec<(Range<usize>, [f32; 4])>,
    /// Whether the glyphs still have other colors.
    pub(crate) fresh: bool,
}

impl Tints {
    fn at(&self, place: usize) -> [f32; 4] {
        let past = self
            .others
            .partition_point(|(range, _)| range.start <= place);
        past.checked_sub(1)
            .map(|last| &self.others[last])
            .filter(|(range, _)| place < range.end)
            .map_or(self.most, |(_, color)| *color)
    }
}

impl Shown {
    /// A text that is only looked at.
    pub(crate) fn plain(flow: Flow) -> Self {
        Self {
            flow,
            swaps: Swaps::default(),
            bends: Vec::new(),
            composed: None,
            stamp: 0,
            letters: None,
            tints: Tints::default(),
        }
    }

    /// The glyphs as they were last rasterized.
    pub(crate) fn letters(&self) -> &[Letter] {
        self.letters.as_ref().map_or(&[], |(_, letters)| letters)
    }

    pub(crate) fn set_tints(&mut self, most: [f32; 4], others: Vec<(Range<usize>, [f32; 4])>) {
        if self.tints.most != most || self.tints.others != others {
            self.tints = Tints {
                most,
                others,
                fresh: true,
            };
        }
    }

    /// Gets the glyphs into the atlas, in their colors.
    pub(crate) fn rasterize(&mut self, rows: usize, scale: f32, atlas: &mut GlyphAtlas) {
        let Self { letters, tints, .. } = self;
        if let Some((epoch, letters)) = letters
            && *epoch == atlas.epoch()
        {
            if std::mem::take(&mut tints.fresh) {
                for letter in letters {
                    letter.color = tints.at(letter.at);
                }
            }
            return;
        }
        let mut letters = Vec::new();
        for row in 0..rows {
            self.flow.glyphs(row, scale, atlas, |glyph| {
                letters.push(Letter {
                    at: glyph.at,
                    row,
                    x: glyph.x,
                    y: glyph.y,
                    ink: match glyph.glyph {
                        Rasterized::Mask(mask) => Ink::Mask(mask),
                        Rasterized::Color(picture) => Ink::Picture(picture),
                    },
                    color: self.tints.at(glyph.at),
                });
            });
        }
        self.letters = Some((atlas.epoch(), letters));
        self.tints.fresh = false;
    }

    /// The place on screen of one in the document.
    pub(crate) fn place(&self, own: usize, ends_row: bool) -> FlowPlace {
        FlowPlace {
            at: self.swaps.to_shown(own),
            ends_row,
        }
    }

    /// The row a place in the document is in, and how far from the left.
    pub(crate) fn caret(&self, own: usize, ends_row: bool) -> (usize, f32) {
        self.flow.caret(self.place(own, ends_row))
    }
}

/// A piece of a line that is laid out by itself. Most lines are one.
pub(crate) struct Part {
    /// In the document, from the start of the line.
    pub(crate) range: Range<usize>,
    /// How many rows it takes up, which is a guess until it is laid out.
    pub(crate) rows: usize,
    /// How wide it is in pixels of the interface, which is a guess too.
    pub(crate) width: f32,
    pub(crate) shown: Option<Box<Shown>>,
}

/// What shows as one line: a line of the document, or several with folded ones between.
pub(crate) struct Line {
    /// How many lines of the document it stands for.
    pub(crate) count: usize,
    pub(crate) parts: Vec<Part>,
}

/// How wide and high parts that aren't laid out are thought to be.
#[derive(Clone, Copy)]
pub(crate) struct Guess {
    pub(crate) digit: f32,
    /// How wide a row can be, when lines wrap.
    pub(crate) room: Option<f32>,
}

impl Guess {
    fn part(&self, range: Range<usize>) -> Part {
        let width = range.len() as f32 * self.digit;
        Part {
            range,
            rows: self
                .room
                .map_or(1, |room| ((width / room).ceil() as usize).max(1)),
            width,
            shown: None,
        }
    }
}

impl Line {
    /// Cuts a line of this length into parts. `cut` finds a place at or before another where it can be.
    pub(crate) fn new(
        count: usize,
        length: usize,
        guess: Guess,
        cut: impl Fn(usize) -> usize,
    ) -> Self {
        let mut line = Self {
            count,
            parts: vec![guess.part(0..length)],
        };
        line.split(0, guess, cut);
        line
    }

    fn split(&mut self, index: usize, guess: Guess, cut: impl Fn(usize) -> usize) {
        let whole = self.parts[index].range.clone();
        if whole.len() <= LONG {
            return;
        }
        let mut parts = Vec::with_capacity(whole.len() / PART + 1);
        let mut start = whole.start;
        while whole.end - start > PART + PART / 2 {
            let end = cut(start + PART);
            let end = if end > start { end } else { whole.end };
            parts.push(guess.part(start..end));
            start = end;
        }
        if start < whole.end {
            parts.push(guess.part(start..whole.end));
        }
        self.parts.splice(index..=index, parts);
    }

    /// Follows an edit that stayed within the line, from here to there. Only the parts it touched have
    /// to be laid out again.
    pub(crate) fn follow(
        &mut self,
        old: Range<usize>,
        added: usize,
        guess: Guess,
        cut: impl Fn(usize) -> usize,
    ) {
        let first = self.part_at(old.start, false);
        let last = self.part_at(old.end, false).max(first);
        let end = self.parts[last].range.end + added - old.len();
        let start = self.parts[first].range.start;
        self.parts
            .splice(first..=last, [guess.part(start..end.max(start))]);
        for part in &mut self.parts[first + 1..] {
            part.range = part.range.start + added - old.len()..part.range.end + added - old.len();
        }
        self.split(first, guess, cut);
    }

    /// The part a place is in, which at the seam of two is the second one unless it ends a row.
    pub(crate) fn part_at(&self, at: usize, ends_row: bool) -> usize {
        self.parts
            .partition_point(|part| {
                if ends_row {
                    part.range.end < at
                } else {
                    part.range.end <= at
                }
            })
            .min(self.parts.len() - 1)
    }

    /// Where a part starts from the left, in a line that doesn't wrap.
    pub(crate) fn left(&self, part: usize) -> f32 {
        self.parts[..part].iter().map(|part| part.width).sum()
    }

    pub(crate) fn width(&self) -> f32 {
        self.left(self.parts.len())
    }
}
