use crate::document::{Caret, Inner};
use crate::view::View;
use crate::view::layout::lines::Desk;

/// With more carets than this none of them looks at how its line is laid out.
const MANY: usize = 1000;

/// Where a caret goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    PageUp,
    PageDown,
    RowStart,
    RowEnd,
    Start,
    End,
}

impl Step {
    fn is_back(self) -> bool {
        matches!(
            self,
            Self::Left | Self::WordLeft | Self::Up | Self::PageUp | Self::RowStart | Self::Start
        )
    }
}

impl Inner {
    /// Where a place inside folded lines ends up when a caret comes by.
    fn past_folds(&self, at: usize, back: bool) -> usize {
        match self.folds.around(at) {
            Some(fold) if back => fold.start,
            Some(fold) => fold.end,
            None => at,
        }
    }
}

impl View {
    /// Moves every caret, or what is selected at it.
    pub(crate) fn go(&mut self, desk: &mut Desk, step: Step, extend: bool) {
        let rows = match step {
            Step::PageUp | Step::PageDown => {
                let rows = (self.metrics.height / self.metrics.row) as usize;
                let rows = rows.saturating_sub(1).max(1);
                let distance = rows as f32 * self.metrics.row;
                self.anchor.offset += if step.is_back() { -distance } else { distance };
                rows
            }
            _ => 1,
        };
        let plain = desk.inner.carets.all().len() > MANY;
        let before = desk.inner.carets.clone();
        let carets = before.map(|caret| {
            let moved = if plain {
                self.step_plainly(desk.inner, caret, step, extend, rows)
            } else {
                self.step(desk, caret, step, extend, rows)
            };
            let anchor = if extend { caret.anchor } else { moved.head };
            Caret { anchor, ..moved }
        });
        desk.inner.place(carets);
    }

    /// Where a selection goes back to when its caret moves away.
    fn leaves(caret: Caret, step: Step, extend: bool) -> Option<Caret> {
        let edge = if step.is_back() {
            caret.start()
        } else {
            caret.end()
        };
        (!extend && !caret.is_empty()).then(|| Caret::at(edge))
    }

    fn step(
        &mut self,
        desk: &mut Desk,
        caret: Caret,
        step: Step,
        extend: bool,
        rows: usize,
    ) -> Caret {
        let from = Self::leaves(caret, step, extend).unwrap_or(caret);
        match step {
            Step::Left | Step::Right => {
                if from != caret {
                    return from;
                }
                self.beside(desk, from, step == Step::Right)
            }
            Step::WordLeft | Step::WordRight => {
                let (line, part, ..) = self.locate(desk, from);
                let backward = self.shown(line, part).flow.reads_left();
                let back = step.is_back() != backward;
                Caret::at(word(desk.inner, from.head, back))
            }
            Step::Up | Step::Down | Step::PageUp | Step::PageDown => {
                self.vertically(desk, from, step.is_back(), rows)
            }
            Step::RowStart => self.row_start(desk, from),
            Step::RowEnd => self.row_end(desk, from),
            Step::Start => Caret::at(0),
            Step::End => Caret::at(desk.inner.text.len()),
        }
    }

    /// Goes one character to the side, as it looks on screen.
    fn beside(&mut self, desk: &mut Desk, caret: Caret, right: bool) -> Caret {
        let (line, ..) = self.locate(desk, caret);
        let start = desk.inner.text.line_start(line);
        let here = self.lines.get(line);
        let part = here.part_at(caret.head - start, caret.ends_row);
        let from = start + here.parts[part].range.start;
        let end = here.parts[part].range.len();
        let shown = self.shown(line, part);
        let mut forward = right;
        if shown.flow.reads_back() {
            let own = caret.head - from;
            let mut place = shown.place(own, caret.ends_row);
            while let Some(next) = shown.flow.beside(place, right) {
                let at = shown.swaps.to_own(next.at);
                if at != own && at <= end {
                    return Caret {
                        ends_row: next.ends_row,
                        ..Caret::at(from + at)
                    };
                }
                place = next;
            }
            forward = right != shown.flow.reads_left();
        }
        let text = &desk.inner.text;
        let next = if forward {
            text.after(caret.head)
        } else {
            text.before(caret.head)
        };
        Caret::at(desk.inner.past_folds(next, !forward))
    }

    pub(crate) fn vertically(
        &mut self,
        desk: &mut Desk,
        caret: Caret,
        up: bool,
        rows: usize,
    ) -> Caret {
        let (mut line, mut part, mut row, x) = self.locate(desk, caret);
        let goal = caret.goal.unwrap_or(x);
        for _ in 0..rows {
            let next = if up {
                match row.checked_sub(1) {
                    Some(above) => Some((line, part, above)),
                    None => self.above(desk.inner, line, part).map(|(line, part)| {
                        self.height(desk, line, part);
                        let rows = self.lines.get(line).parts[part].rows;
                        (line, part, if self.look.wrap { rows - 1 } else { 0 })
                    }),
                }
            } else if self.look.wrap && row + 1 < self.lines.get(line).parts[part].rows {
                Some((line, part, row + 1))
            } else {
                self.below(desk.inner, line, part).map(|(line, part)| {
                    self.height(desk, line, part);
                    (line, part, 0)
                })
            };
            let Some(next) = next else {
                let edge = if up { 0 } else { desk.inner.text.len() };
                return Caret {
                    goal: Some(goal),
                    ..Caret::at(edge)
                };
            };
            (line, part, row) = next;
        }
        Caret {
            goal: Some(goal),
            ..self.place_in_row(desk, (line, part, row), goal)
        }
    }

    /// Goes to the first character of a row that isn't a space, and then in front of those.
    fn row_start(&mut self, desk: &mut Desk, caret: Caret) -> Caret {
        let (line, part, row, _) = self.locate(desk, caret);
        let text = &desk.inner.text;
        let start = text.line_start(line);
        if row == 0 && part == 0 {
            return Caret::at(first_written(text, line, caret.head));
        }
        let shown = self.shown(line, part);
        let own = shown.swaps.to_own(shown.flow.range(row).start);
        Caret::at(start + self.lines.get(line).parts[part].range.start + own)
    }

    fn row_end(&mut self, desk: &mut Desk, caret: Caret) -> Caret {
        let (line, part, row, _) = self.locate(desk, caret);
        let start = desk.inner.text.line_start(line);
        let parts = &self.lines.get(line).parts;
        if !self.look.wrap || part + 1 == parts.len() && row + 1 == parts[part].rows {
            return Caret::at(start + parts[parts.len() - 1].range.end);
        }
        let shown = self.shown(line, part);
        let own = shown.swaps.to_own(shown.flow.range(row).end);
        Caret {
            ends_row: true,
            ..Caret::at(start + parts[part].range.start + own.min(parts[part].range.len()))
        }
    }

    /// Moves a caret by what its line says alone.
    fn step_plainly(
        &self,
        inner: &Inner,
        caret: Caret,
        step: Step,
        extend: bool,
        rows: usize,
    ) -> Caret {
        let text = &inner.text;
        let from = Self::leaves(caret, step, extend).unwrap_or(caret);
        let line = text.line_at(from.head);
        let at = match step {
            Step::Left | Step::Right if from != caret => from.head,
            Step::Left => text.before(from.head),
            Step::Right => text.after(from.head),
            Step::WordLeft | Step::WordRight => word(inner, from.head, step.is_back()),
            Step::Up | Step::Down | Step::PageUp | Step::PageDown => {
                let tab = self.tab(inner);
                let digit = self.metrics.digit;
                let goal = from
                    .goal
                    .unwrap_or_else(|| text.column(from.head, tab) as f32 * digit);
                let next = if step.is_back() {
                    line.checked_sub(rows)
                } else {
                    Some(line + rows).filter(|&next| next < text.lines())
                };
                let edge = if step.is_back() { 0 } else { text.len() };
                let column = (goal / digit).round() as usize;
                let at = next.map_or(edge, |next| text.at_column(next, column, tab));
                return Caret {
                    goal: Some(goal),
                    ..Caret::at(inner.past_folds(at, step.is_back()))
                };
            }
            Step::RowStart => first_written(text, line, from.head),
            Step::RowEnd => text.line_end(line),
            Step::Start => 0,
            Step::End => text.len(),
        };
        Caret::at(inner.past_folds(at, step.is_back()))
    }
}

fn word(inner: &Inner, at: usize, back: bool) -> usize {
    let next = if back {
        inner.text.word_before(at)
    } else {
        inner.text.word_after(at)
    };
    inner.past_folds(next, back)
}

/// The first place in a line behind its indent, or its start for a caret that is there.
fn first_written(text: &crate::document::Text, line: usize, at: usize) -> usize {
    let start = text.line_start(line);
    let written = start + text.indent(line).len();
    if at == written { start } else { written }
}
