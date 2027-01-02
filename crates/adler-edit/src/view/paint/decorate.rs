use std::ops::Range;

use adler_scene::Color;

use crate::document::{Caret, Inner};
use crate::find::Matcher;
use crate::view::View;
use crate::view::layout::line::{Shown, Swap, SwapKind};
use crate::view::paint::scenery::{Block, Patch};
use crate::writing::Pair;

/// Other places with the text that is selected aren't looked for when it is longer.
const LONGEST_SAME: usize = 200;
/// Around what is on screen matches are looked for in lines up to this length.
const LONGEST_LINE: usize = 64 * 1024;
/// How round marks around words are, and folded lines, in pixels of the interface.
const MARK_RADIUS: f32 = 2.0;
const FOLD_RADIUS: f32 = 4.0;
const DOT: f32 = 1.5;

/// What is marked in the text on screen, in order.
#[derive(Default)]
pub(crate) struct Marked {
    found: Vec<Range<usize>>,
    same: Vec<Range<usize>>,
    wrong: Vec<Range<usize>>,
}

/// How far a mark goes where its range goes on in the next row.
#[derive(Clone, Copy, PartialEq)]
enum Reach {
    Text,
    Edge,
}

impl View {
    pub(crate) fn marked(&self, inner: &Inner, shown: &Range<usize>) -> Marked {
        let text = &inner.text;
        let start = text.line_start(text.line_at(shown.start));
        let end = text.line_end(text.line_at(shown.end));
        let lines = text.floor(start.max(shown.start.saturating_sub(LONGEST_LINE)))
            ..text.floor(end.min(shown.end + LONGEST_LINE));
        let mut same = Vec::new();
        let main = inner.carets.main();
        if self.look.marks && !main.is_empty() && main.range().len() <= LONGEST_SAME {
            let wanted = text.slice(main.range());
            let worth = !wanted.trim().is_empty() && !wanted.contains('\n');
            if let Some(matcher) = Matcher::literal(&wanted).filter(|_| worth) {
                matcher.each(text, lines.clone(), |hit| {
                    same.push(hit);
                    true
                });
            }
        }
        Marked {
            found: inner.search.within(text, lines),
            same,
            wrong: inner.spelling.within(shown.clone()).collect(),
        }
    }

    /// Gives the text of a block the colors of the runs in it.
    pub(crate) fn tint(&mut self, inner: &Inner, block: &Block) {
        let start = inner.text.line_start(block.line);
        let most = self.color().premultiplied();
        let wrong = self.look.colors.wrong.premultiplied();
        for part in block.parts.clone() {
            let range = &self.lines.get(block.line).parts[part].range;
            let (from, to) = (start + range.start, start + range.end);
            let swaps = &self.shown(block.line, part).swaps;
            let mut tints: Vec<(Range<usize>, [f32; 4])> = inner
                .runs
                .within(from..to)
                .filter_map(|(range, style)| {
                    let color = self.run_look(inner, *style).color?;
                    let range = swaps.to_shown(range.start.max(from) - from)
                        ..swaps.to_shown(range.end.min(to) - from);
                    Some((range, color.premultiplied()))
                })
                .collect();
            let runs = tints.len();
            let hidden = swaps.0.iter().filter(|swap| swap.kind == SwapKind::Hidden);
            tints.extend(hidden.map(|swap| (swap.shown.clone(), wrong)));
            if tints.len() > runs {
                tints.sort_by_key(|(range, _)| range.start);
            }
            self.shown_mut(block.line, part).set_tints(most, tints);
        }
    }

    fn color(&self) -> Color {
        self.room.map_or(Color::TRANSPARENT, |room| room.color)
    }

    /// The rectangles behind a range of the document in a block.
    fn behind(
        &self,
        inner: &Inner,
        block: &Block,
        range: &Range<usize>,
        reach: Reach,
    ) -> Vec<[f32; 4]> {
        let start = inner.text.line_start(block.line);
        let parts = &self.lines.get(block.line).parts;
        let metrics = &self.metrics;
        let mut rects = Vec::new();
        for part in block.parts.clone() {
            let (here, last) = (&parts[part], part + 1 == parts.len());
            let (from, to) = (start + here.range.start, start + here.range.end);
            if range.start > to || range.end < from || (range.start == to && !last) {
                continue;
            }
            let shown = self.shown(block.line, part);
            let covered = shown.swaps.to_shown(range.start.max(from) - from)
                ..shown.swaps.to_shown(range.end.min(to) - from);
            let left = self.text_left(block.line, part);
            for row in 0..here.rows {
                let row_end = shown.flow.range(row).end;
                let mut stretches = shown.flow.behind(row, covered.clone());
                let ends_line = last && row + 1 == here.rows;
                let goes_on = if ends_line {
                    range.end > to
                } else {
                    covered.end > row_end || range.end > to
                };
                if reach == Reach::Edge
                    && goes_on
                    && covered.start <= row_end
                    && (self.look.wrap || last)
                {
                    let edge = (metrics.width - left) / metrics.scale;
                    match stretches.last_mut() {
                        Some(stretch) => stretch[1] = stretch[1].max(edge),
                        None if ends_line => {
                            let (_, x) = shown.caret(here.range.len(), false);
                            stretches.push([x, edge]);
                        }
                        None => {}
                    }
                }
                rects.extend(
                    stretches
                        .into_iter()
                        .map(|stretch| self.row_rect(block, left, row, stretch)),
                );
            }
        }
        rects
    }

    /// The rectangle a stretch of a row takes up, as high as the row.
    fn row_rect(&self, block: &Block, left: f32, row: usize, stretch: [f32; 2]) -> [f32; 4] {
        let [x0, x1] = stretch.map(|x| (left + x * self.metrics.scale).round());
        let top = block.top + row as f32 * self.metrics.row;
        [x0, top, x1 - x0, self.metrics.row]
    }

    fn patch(&self, rect: [f32; 4], color: Color) -> Patch {
        Patch {
            rect,
            color: color.premultiplied(),
            radius: 0.0,
        }
    }

    /// A mark around some text, which leaves a little room between rows.
    fn mark(&self, [x, y, width, height]: [f32; 4], color: Color) -> Patch {
        let inset = self.metrics.scale.round();
        Patch {
            radius: MARK_RADIUS * self.metrics.scale,
            ..self.patch([x, y + inset, width, height - 2.0 * inset], color)
        }
    }

    /// Finds what is behind and over the text of a block.
    pub(crate) fn decorate(&mut self, inner: &Inner, block: &mut Block, marked: &Marked) {
        let text = &inner.text;
        let count = self.lines.get(block.line).count;
        let line = text.line_start(block.line)..text.line_end(block.line + count - 1);
        let main = inner.carets.main();
        block.current = line.start <= main.head && main.head <= line.end;
        if block.starts && self.look.folding {
            let folded = count > 1;
            block.fold = (folded || inner.can_fold(block.line)).then_some(folded);
        }
        let carets = inner.carets.all();
        let first = carets.partition_point(|caret| caret.end() < line.start);
        let carets = carets[first..]
            .iter()
            .take_while(|caret| caret.start() <= line.end);
        let pair = self.pair(inner);
        let (under, over) = self.around(inner, block, marked, carets, pair);
        (block.under, block.over) = (under, over);
    }

    fn around<'a>(
        &self,
        inner: &Inner,
        block: &Block,
        marked: &Marked,
        carets: impl Iterator<Item = &'a Caret> + Clone,
        pair: Option<Pair>,
    ) -> (Vec<Patch>, Vec<Patch>) {
        let (colors, metrics) = (&self.look.colors, &self.metrics);
        let (mut under, mut over) = (Vec::new(), Vec::new());
        if self.look.current_line && self.focused && carets.clone().any(Caret::is_empty) {
            let height = block.rows as f32 * metrics.row;
            let width = metrics.width - metrics.gutter;
            under.push(self.patch([metrics.gutter, block.top, width, height], colors.line));
        }
        let place = self.text_of(inner, block);
        let reaches = |range: &&Range<usize>| range.end > place.start && range.start < place.end;
        let mut marks = |range: &Range<usize>, color: Color| {
            let rects = self.behind(inner, block, range, Reach::Text);
            under.extend(rects.into_iter().map(|rect| self.mark(rect, color)));
        };
        for same in marked.same.iter().filter(reaches) {
            if !carets.clone().any(|caret| caret.range() == *same) {
                marks(same, colors.same);
            }
        }
        let main = inner.carets.main().range();
        for found in marked.found.iter().filter(reaches) {
            let current = *found == main;
            let color = if current {
                colors.current_found
            } else {
                colors.found
            };
            marks(found, color);
        }
        match pair {
            Some(Pair::Matched(one, other)) => {
                for bracket in [&one, &other].into_iter().filter(reaches) {
                    marks(bracket, colors.bracket);
                }
            }
            Some(Pair::Alone(bracket)) if reaches(&&bracket) => {
                marks(&bracket, colors.wrong.with_alpha(colors.wrong.a * 0.35));
            }
            _ => {}
        }
        for caret in carets.filter(|caret| !caret.is_empty()) {
            let range = caret.range();
            if !marked.found.contains(&range) {
                let rects = self.behind(inner, block, &range, Reach::Edge);
                under.extend(
                    rects
                        .into_iter()
                        .map(|rect| self.patch(rect, colors.selection)),
                );
            }
        }
        for wrong in marked.wrong.iter().filter(reaches) {
            for [x, y, width, _] in self.behind(inner, block, wrong, Reach::Text) {
                self.dots([x, y + metrics.baseline, width], &mut over);
            }
        }
        for part in block.parts.clone() {
            let shown = self.shown(block.line, part);
            let left = self.text_left(block.line, part);
            for swap in &shown.swaps.0 {
                match swap.kind {
                    SwapKind::Fold => self.pill(block, left, shown, swap, &mut under),
                    SwapKind::Composing => {
                        let marked = inner
                            .composing
                            .as_ref()
                            .and_then(|text| text.marked.clone());
                        let marked = marked.map(|marked| {
                            swap.shown.start + marked.start..swap.shown.start + marked.end
                        });
                        for row in 0..block.rows {
                            for stretch in shown.flow.behind(row, swap.shown.clone()) {
                                let [x, y, width, _] = self.row_rect(block, left, row, stretch);
                                let thin = metrics.scale.round();
                                let y = y + metrics.baseline + 2.0 * thin;
                                over.push(self.patch([x, y, width, thin], self.color()));
                            }
                            for marked in marked.iter().filter(|marked| !marked.is_empty()) {
                                for stretch in shown.flow.behind(row, marked.clone()) {
                                    let rect = self.row_rect(block, left, row, stretch);
                                    under.push(self.patch(rect, colors.selection));
                                }
                            }
                        }
                    }
                    SwapKind::Tab | SwapKind::Hidden => {}
                }
            }
        }
        (under, over)
    }

    /// What is behind the dots that stand for folded lines.
    fn pill(&self, block: &Block, left: f32, shown: &Shown, swap: &Swap, under: &mut Vec<Patch>) {
        let inset = (self.metrics.row * 0.2).round();
        for row in 0..block.rows {
            for stretch in shown.flow.behind(row, swap.shown.clone()) {
                let [x, y, width, height] = self.row_rect(block, left, row, stretch);
                let rect = [x, y + inset, width, height - 2.0 * inset];
                under.push(Patch {
                    radius: FOLD_RADIUS * self.metrics.scale,
                    ..self.patch(rect, self.look.colors.fold)
                });
            }
        }
    }

    /// The line of dots under a word that is spelled wrong.
    fn dots(&self, [x, baseline, width]: [f32; 3], over: &mut Vec<Patch>) {
        let size = (DOT * self.metrics.scale).round().max(1.0);
        let top = baseline + (2.0 * self.metrics.scale).round();
        let count = (width / (size * 2.0)) as usize;
        over.extend((0..count).map(|index| {
            let rect = [x + index as f32 * size * 2.0, top, size, size];
            Patch {
                radius: size * 0.5,
                ..self.patch(rect, self.look.colors.wrong)
            }
        }));
    }

    fn pair(&mut self, inner: &Inner) -> Option<Pair> {
        if !self.look.marks || !self.focused {
            return None;
        }
        let now = (inner.revision, inner.carets.main().head);
        if self
            .scenery
            .pair
            .as_ref()
            .is_none_or(|(then, _)| *then != now)
        {
            self.scenery.pair = Some((now, inner.pair()));
        }
        let (_, pair) = self.scenery.pair.as_ref()?;
        pair.clone().filter(|_| inner.carets.main().is_empty())
    }
}
