use adler_scene::{FlowPlace, TextSystem};

use super::line::SwapKind;
use super::lines::Desk;
use crate::document::{Caret, Inner, Splice};
use crate::view::View;

/// Jumps further than this many screens don't go by every line in between.
const NEAR: f32 = 2.0;
const SAMPLED: usize = 2000;
/// How close the caret comes to an edge before the view follows it, in pixels of the interface.
const MARGIN: f32 = 6.0;
const SIDE_MARGIN: f32 = 32.0;

/// The part of a line that is at the top of the view. Everything else is placed from there, so what is
/// on screen stays put whatever the lines above it turn out to be.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Anchor {
    pub(crate) line: usize,
    pub(crate) part: usize,
    /// How far down in it the view starts.
    pub(crate) offset: f32,
}

impl Anchor {
    pub(crate) fn line(line: usize) -> Self {
        Self {
            line,
            part: 0,
            offset: if line == 0 { f32::MIN } else { 0.0 },
        }
    }

    pub(crate) fn follow(&mut self, splice: &Splice) {
        if self.line > splice.line + splice.removed {
            self.line = self.line + splice.added - splice.removed;
        } else if self.line > splice.line {
            self.line = self.line.min(splice.line + splice.added);
            self.part = 0;
        }
    }
}

/// Where a view is scrolled to, in pixels of the interface. Heights are guesses where lines wrap.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scrolled {
    pub top: f32,
    pub height: f32,
    pub left: f32,
    pub width: f32,
    /// How much of it there is room for.
    pub room: [f32; 2],
}

impl View {
    pub(crate) fn height(&mut self, desk: &mut Desk, line: usize, part: usize) -> f32 {
        self.load(desk.inner, line);
        if self.look.wrap {
            self.shape(desk, line, part);
            self.lines.get(line).parts[part].rows as f32 * self.metrics.row
        } else {
            self.metrics.row
        }
    }

    /// What is below a part of a line.
    pub(crate) fn below(
        &mut self,
        inner: &Inner,
        line: usize,
        part: usize,
    ) -> Option<(usize, usize)> {
        self.load(inner, line);
        let here = self.lines.get(line);
        if self.look.wrap && part + 1 < here.parts.len() {
            return Some((line, part + 1));
        }
        let next = line + here.count;
        (next < inner.text.lines()).then_some((next, 0))
    }

    pub(crate) fn above(
        &mut self,
        inner: &Inner,
        line: usize,
        part: usize,
    ) -> Option<(usize, usize)> {
        if self.look.wrap && part > 0 {
            return Some((line, part - 1));
        }
        let before = inner.folds.above(line.checked_sub(1)?).1;
        self.load(inner, before);
        let last = self.lines.get(before).parts.len() - 1;
        Some((before, if self.look.wrap { last } else { 0 }))
    }

    /// Makes the anchor the part that is at the very top.
    pub(crate) fn settle_anchor(&mut self, desk: &mut Desk) {
        let Anchor { line, part, .. } = self.anchor;
        self.load(desk.inner, line);
        self.anchor.part = part.min(self.lines.get(line).parts.len() - 1);
        while self.anchor.offset < 0.0 {
            let Anchor { line, part, .. } = self.anchor;
            let Some((line, part)) = self.above(desk.inner, line, part) else {
                self.anchor.offset = self.anchor.offset.max(-self.metrics.padding[0]);
                break;
            };
            (self.anchor.line, self.anchor.part) = (line, part);
            self.anchor.offset += self.height(desk, line, part);
        }
        loop {
            let Anchor { line, part, offset } = self.anchor;
            let height = self.height(desk, line, part);
            if offset < height {
                break;
            }
            let Some((line, part)) = self.below(desk.inner, line, part) else {
                break;
            };
            self.anchor = Anchor {
                line,
                part,
                offset: offset - height,
            };
        }
    }

    /// How much room stays below the last line when it is scrolled all the way down.
    fn room_below(&self) -> f32 {
        let Self { metrics, look, .. } = self;
        metrics.padding[2].max(look.room_below * metrics.height)
    }

    /// Scrolls up again where there is nothing left to show below.
    pub(crate) fn stay_inside(&mut self, desk: &mut Desk) {
        self.settle_anchor(desk);
        let Anchor { line, part, offset } = self.anchor;
        let (mut at, mut end) = (Some((line, part)), -offset);
        let wanted = self.metrics.height - self.room_below();
        while let Some((line, part)) = at {
            end += self.height(desk, line, part);
            if end >= wanted {
                return;
            }
            at = self.below(desk.inner, line, part);
        }
        self.anchor.offset -= wanted - end;
        self.settle_anchor(desk);
    }

    /// Scrolls by pixels of the interface. Says whether that moved it.
    pub fn scroll_by(&mut self, system: &mut TextSystem, [dx, dy]: [f32; 2]) -> bool {
        self.with(system, |view, desk| {
            let before = (view.anchor, view.left);
            let (dx, dy) = (dx * view.metrics.scale, dy * view.metrics.scale);
            if dy.abs() > view.metrics.height * NEAR {
                let top = view.top(desk.inner) + dy;
                view.go_to(desk, top);
            } else if dy != 0.0 {
                view.anchor.offset += dy;
                view.stay_inside(desk);
            }
            view.left = (view.left + dx).clamp(0.0, view.most_left());
            view.follow = false;
            let moved = before != (view.anchor, view.left);
            view.dirty |= moved;
            moved
        })
        .unwrap_or_default()
    }

    /// Scrolls to places like those in [`Scrolled`], of which either can stay as it is.
    pub fn scroll_to(&mut self, system: &mut TextSystem, left: Option<f32>, top: Option<f32>) {
        self.with(system, |view, desk| {
            if let Some(top) = top {
                view.go_to(desk, top * view.metrics.scale);
            }
            if let Some(left) = left {
                view.left = (left * view.metrics.scale).clamp(0.0, view.most_left());
            }
            view.follow = false;
            view.dirty = true;
        });
    }

    pub(crate) fn most_left(&self) -> f32 {
        let Self { metrics, .. } = self;
        if self.look.wrap {
            return 0.0;
        }
        let text = self.widest * metrics.scale + metrics.left() + metrics.padding[1];
        (text + 2.0 * metrics.scale - metrics.width)
            .max(0.0)
            .round()
    }

    /// Guesses how many rows there are above a line.
    fn rows_above(&self, inner: &Inner, line: usize) -> f32 {
        let (hidden, line) = inner.folds.above(line);
        let wrapped = if self.look.wrap {
            self.spread * inner.text.line_start(line) as f32
        } else {
            0.0
        };
        (line - hidden) as f32 + wrapped
    }

    /// Guesses how far down the view is.
    fn top(&self, inner: &Inner) -> f32 {
        let parts: usize = self.lines.get(self.anchor.line).parts[..self.anchor.part]
            .iter()
            .map(|part| part.rows)
            .sum();
        let rows = self.rows_above(inner, self.anchor.line) + parts as f32;
        rows * self.metrics.row + self.anchor.offset + self.metrics.padding[0]
    }

    fn whole_height(&self, inner: &Inner) -> f32 {
        let lines = inner.text.lines() - inner.folds.hidden();
        let wrapped = if self.look.wrap {
            self.spread * inner.text.len() as f32
        } else {
            0.0
        };
        (lines as f32 + wrapped) * self.metrics.row + self.metrics.padding[0] + self.room_below()
    }

    fn go_to(&mut self, desk: &mut Desk, top: f32) {
        let (inner, row) = (&*desk.inner, self.metrics.row);
        let most = self.whole_height(inner) - self.metrics.height;
        let top = if top >= most { f32::MAX } else { top };
        let rows = (top - self.metrics.padding[0]) / row;
        let (mut low, mut high) = (0, inner.text.lines() - inner.folds.hidden());
        while high - low > 1 {
            let middle = (low + high) / 2;
            if self.rows_above(inner, inner.folds.line_shown(middle)) <= rows {
                low = middle;
            } else {
                high = middle;
            }
        }
        let line = inner.folds.line_shown(low);
        self.load(inner, line);
        let parts = &self.lines.get(line).parts;
        let mut offset = (rows - self.rows_above(inner, line)) * row;
        let mut part = 0;
        while self.look.wrap && part + 1 < parts.len() && offset >= parts[part].rows as f32 * row {
            offset -= parts[part].rows as f32 * row;
            part += 1;
        }
        let height = if self.look.wrap {
            parts[part].rows as f32
        } else {
            1.0
        } * row;
        let last = line + self.lines.get(line).count == inner.text.lines();
        self.anchor = Anchor {
            line,
            part,
            offset: if last {
                offset.min(height * 2.0)
            } else {
                offset.min(height)
            },
        };
        self.stay_inside(desk);
    }

    /// Looks at some of the lines to guess how often they wrap.
    fn sample(&mut self, inner: &Inner) {
        let (lines, length) = (inner.text.lines(), inner.text.len());
        let (known_lines, known_length) = self.spread_of;
        let close = |now: usize, known: usize| now.abs_diff(known) * 10 <= known;
        if !self.look.wrap || close(lines, known_lines) && close(length, known_length) {
            return;
        }
        let guess = self.guess();
        let Some(room) = guess.room else {
            return;
        };
        let step = lines.div_ceil(SAMPLED);
        let (mut more, mut bytes) = (0.0, 0);
        for line in (0..lines).step_by(step) {
            let length = inner.text.line_range(line).len();
            more += ((length as f32 * guess.digit / room).ceil() - 1.0).max(0.0);
            bytes += length + 1;
        }
        self.spread = more / bytes as f32;
        self.spread_of = (lines, length);
    }

    /// Where a caret is: the part of the line, the row in that, and how far from the left of the text.
    pub(crate) fn locate(&mut self, desk: &mut Desk, caret: Caret) -> (usize, usize, usize, f32) {
        let line = desk
            .inner
            .folds
            .above(desk.inner.text.line_at(caret.head))
            .1;
        self.load(desk.inner, line);
        let own = caret.head - desk.inner.text.line_start(line);
        let mut part = self.lines.get(line).part_at(own, caret.ends_row);
        self.shape(desk, line, part);
        // Laying it out may have moved the seam between parts past the caret.
        let now = self.lines.get(line).part_at(own, caret.ends_row);
        if now != part {
            part = now;
            self.shape(desk, line, part);
        }
        let here = &self.lines.get(line).parts[part];
        let shown = self.shown(line, part);
        let composing = desk.inner.composing.as_ref().and_then(|composing| {
            let swaps = &shown.swaps.0;
            let swap = swaps.iter().find(|swap| swap.kind == SwapKind::Composing)?;
            let inside = composing
                .marked
                .as_ref()
                .map(|marked| swap.shown.start + marked.end);
            Some(FlowPlace {
                at: inside.unwrap_or(swap.shown.end),
                ends_row: false,
            })
        });
        let place = composing
            .filter(|_| caret == desk.inner.carets.main())
            .unwrap_or_else(|| shown.place(own - here.range.start, caret.ends_row));
        let (row, x) = shown.flow.caret(place);
        let row = row.min(here.rows - 1);
        let left = if self.look.wrap {
            0.0
        } else {
            self.lines.get(line).left(part)
        };
        (line, if self.look.wrap { part } else { 0 }, row, x + left)
    }

    /// How far below the top of the view a part of a line is, if that isn't far away.
    fn distance(&mut self, desk: &mut Desk, line: usize, part: usize) -> Option<f32> {
        let Anchor {
            line: first,
            part: first_part,
            offset,
        } = self.anchor;
        let far = self.metrics.height * NEAR;
        let mut at = (first, first_part);
        let mut top = -offset;
        if (line, part) >= at {
            while at != (line, part) {
                if top > far || at > (line, part) {
                    return None;
                }
                top += self.height(desk, at.0, at.1);
                at = self.below(desk.inner, at.0, at.1)?;
            }
        } else {
            while at != (line, part) {
                if top < -far || at < (line, part) {
                    return None;
                }
                at = self.above(desk.inner, at.0, at.1)?;
                top -= self.height(desk, at.0, at.1);
            }
        }
        Some(top)
    }

    fn reveal(&mut self, desk: &mut Desk, caret: Caret) {
        self.settle_anchor(desk);
        let (line, part, row, x) = self.locate(desk, caret);
        let metrics = self.metrics;
        let down = row as f32 * metrics.row;
        let room = metrics.height - metrics.row;
        let margin = (MARGIN * metrics.scale).min(room * 0.5).max(0.0);
        match self.distance(desk, line, part).map(|top| top + down) {
            Some(top) if top < margin => self.anchor.offset += top - margin,
            Some(top) if top > room - margin => self.anchor.offset += top - room + margin,
            Some(_) => {}
            None => {
                self.anchor = Anchor {
                    line,
                    part,
                    offset: down - room * 0.5,
                }
            }
        }
        if self.look.wrap {
            return;
        }
        self.widest = self.widest.max(x);
        let x = x * metrics.scale;
        let room = metrics.width - metrics.left() - metrics.padding[1];
        let margin = (SIDE_MARGIN * metrics.scale).min(room * 0.25).max(0.0);
        if x - self.left < margin {
            self.left = (x - margin).max(0.0).round();
        } else if x - self.left > room - margin {
            self.left = (x - room + margin).round();
        }
    }

    /// Settles where the view is for the next frame.
    pub(crate) fn settle_place(&mut self, desk: &mut Desk) {
        self.sample(desk.inner);
        if std::mem::take(&mut self.follow) {
            self.reveal(desk, desk.inner.carets.main());
        }
        self.stay_inside(desk);
        desk.inner.first = self.anchor.line;
    }

    /// Notes where it is scrolled to now, once everything on screen is laid out.
    pub(crate) fn note_scrolled(&mut self, inner: &Inner, at_end: bool) {
        let metrics = self.metrics;
        let most = (self.whole_height(inner) - metrics.height).max(0.0);
        let at_start = self.anchor.line == 0 && self.anchor.offset <= -metrics.padding[0];
        let top = match (at_start, at_end) {
            (true, _) => 0.0,
            (_, true) => most,
            _ => self.top(inner).clamp(0.0, most),
        };
        let now = Scrolled {
            top: top / metrics.scale,
            height: (most + metrics.height) / metrics.scale,
            left: self.left / metrics.scale,
            width: (self.most_left() + metrics.width) / metrics.scale,
            room: [
                metrics.width / metrics.scale,
                metrics.height / metrics.scale,
            ],
        };
        self.scrolled = Some(now);
    }

    /// Where it is scrolled to, as of the last frame.
    pub fn scrolled(&self) -> Option<Scrolled> {
        self.scrolled
    }
}
