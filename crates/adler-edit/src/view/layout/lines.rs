use std::collections::VecDeque;
use std::ops::Range;

use adler_scene::{TextSpan, TextSystem};

use super::line::{DOTS, Guess, LONG, Line, PART, Shown, Swap, SwapKind, Swaps, Tints};
use crate::document::{Inner, Splice, Text};
use crate::view::View;

/// This many new lines are laid out between those that stay. With more, those below start over.
const BETWEEN: usize = 64;

/// What laying out needs besides the view.
pub(crate) struct Desk<'a> {
    pub(crate) inner: &'a mut Inner,
    pub(crate) system: &'a mut TextSystem,
}

/// The lines around what is on screen, one after another.
#[derive(Default)]
pub(crate) struct Lines {
    first: usize,
    /// A line without parts has changed and isn't looked at yet.
    all: VecDeque<Line>,
}

fn stale() -> Line {
    Line {
        count: 1,
        parts: Vec::new(),
    }
}

impl Lines {
    pub(crate) fn clear(&mut self) {
        self.all.clear();
    }

    fn end(&self) -> usize {
        self.first + self.all.iter().map(|line| line.count).sum::<usize>()
    }

    /// Where a line of the document is in here.
    fn index(&self, line: usize) -> Option<usize> {
        let mut first = self.first;
        self.all.iter().position(|shown| {
            let here = first == line;
            first += shown.count;
            here
        })
    }

    pub(crate) fn get(&self, line: usize) -> &Line {
        &self.all[self.index(line).expect("the line was loaded")]
    }

    fn get_mut(&mut self, line: usize) -> &mut Line {
        let index = self.index(line).expect("the line was loaded");
        &mut self.all[index]
    }

    /// Keeps only these lines of the document.
    pub(crate) fn keep(&mut self, lines: Range<usize>) {
        while self
            .all
            .front()
            .is_some_and(|line| self.first + line.count <= lines.start)
        {
            self.first += self.all.pop_front().map_or(0, |line| line.count);
        }
        while self.end() > lines.end
            && self
                .all
                .back()
                .is_some_and(|line| self.end() - line.count >= lines.end)
        {
            self.all.pop_back();
        }
    }

    /// Follows an edit. Says whether the line it starts in can stay as it is in parts.
    pub(crate) fn follow(&mut self, splice: &Splice, alone: bool, guess: Guess, text: &Text) {
        let Splice {
            line,
            removed,
            added,
            ..
        } = *splice;
        if line + removed < self.first {
            self.first = self.first + added - removed;
            return;
        }
        if line >= self.end() {
            return;
        }
        let Some(index) = self.index(line) else {
            return self.clear();
        };
        let within = removed == 0 && added == 0 && self.all[index].count == 1;
        if within && self.edit(index, splice, alone, guess, text) {
            return;
        }
        let mut gone = 0;
        let mut count = 0;
        while gone <= removed && index + count < self.all.len() {
            gone += self.all[index + count].count;
            count += 1;
        }
        if added > BETWEEN || gone <= removed {
            self.all.truncate(index);
            return;
        }
        let fresh = added + gone - removed;
        let after = self.all.split_off(index + count);
        self.all.truncate(index);
        self.all.extend((0..fresh).map(|_| stale()));
        self.all.extend(after);
    }

    fn edit(
        &mut self,
        index: usize,
        splice: &Splice,
        alone: bool,
        guess: Guess,
        text: &Text,
    ) -> bool {
        let line = &mut self.all[index];
        let &Splice {
            column,
            before,
            after,
            ..
        } = splice;
        match &mut line.parts[..] {
            [part] if part.range.len() + after - before <= LONG => {
                part.range.end = part.range.end + after - before;
                part.shown = None;
                true
            }
            [_, _, ..] if alone => {
                let start = text.line_start(splice.line);
                let cut = |at| text.floor(start + at) - start;
                line.follow(column..column + before, after, guess, cut);
                true
            }
            _ => false,
        }
    }
}

/// How many lines of the document show as one, and where that ends.
fn extent(inner: &Inner, line: usize) -> (usize, usize) {
    let (text, mut last) = (&inner.text, line);
    let mut shown = text.line_range(line);
    while let Some(fold) = inner.folds.first_in(&shown) {
        last = text.line_at(fold.end);
        shown = fold.end..text.line_end(last);
    }
    (last - line + 1, shown.end)
}

fn hides(character: char) -> bool {
    character.is_control()
        || matches!(character, '\u{ad}' | '\u{200b}' | '\u{feff}' | '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}')
}

/// Puts together what a part of a line shows.
struct Writer {
    shown: String,
    swaps: Vec<Swap>,
    /// Where the part starts in the document.
    start: usize,
    column: usize,
    tab: usize,
}

impl Writer {
    fn swap(&mut self, own: Range<usize>, shown: &str, kind: SwapKind) {
        let at = self.shown.len();
        self.shown.push_str(shown);
        self.column += shown.chars().count();
        self.swaps.push(Swap {
            own: own.start - self.start..own.end - self.start,
            shown: at..self.shown.len(),
            kind,
        });
    }

    fn text(&mut self, text: &Text, range: Range<usize>) {
        let mut at = range.start;
        for piece in text.pieces(range) {
            if piece.bytes().all(|byte| (b' '..=b'~').contains(&byte)) {
                self.shown.push_str(piece);
                self.column += piece.len();
                at += piece.len();
                continue;
            }
            for character in piece.chars() {
                let end = at + character.len_utf8();
                if character == '\t' {
                    let width = self.tab - self.column % self.tab;
                    self.swap(at..end, &" ".repeat(width), SwapKind::Tab);
                } else if hides(character) {
                    let picture = match character {
                        '\0'..='\x1f' => char::from_u32(0x2400 + character as u32).unwrap_or('•'),
                        '\x7f' => '␡',
                        _ => '•',
                    };
                    self.swap(at..end, picture.encode_utf8(&mut [0; 4]), SwapKind::Hidden);
                } else {
                    self.shown.push(character);
                    self.column += 1;
                }
                at = end;
            }
        }
    }
}

impl View {
    pub(crate) fn guess(&self) -> Guess {
        Guess {
            digit: self.metrics.digit,
            room: self.look.wrap.then(|| self.metrics.text_width()),
        }
    }

    /// Gets a line ready to be looked at. It has to be one that shows.
    pub(crate) fn load(&mut self, inner: &Inner, line: usize) {
        let lines = &mut self.lines;
        let index = match lines.index(line) {
            Some(index) => index,
            None if line == lines.end() && !lines.all.is_empty() => {
                lines.all.push_back(stale());
                lines.all.len() - 1
            }
            None if !lines.all.is_empty()
                && line < lines.first
                && inner.folds.above(lines.first - 1).1 == line =>
            {
                lines.first = line;
                lines.all.push_front(stale());
                0
            }
            None => {
                lines.first = line;
                lines.all.clear();
                lines.all.push_back(stale());
                0
            }
        };
        if !lines.all[index].parts.is_empty() {
            return;
        }
        let (count, end) = extent(inner, line);
        let mut covered = lines.all[index].count;
        while covered < count && index + 1 < lines.all.len() {
            covered += lines.all.remove(index + 1).map_or(0, |line| line.count);
        }
        let start = inner.text.line_start(line);
        let guess = self.guess();
        let cut = |at: usize| {
            let at = inner.text.floor(start + at);
            let fold = inner.folds.first_in(&(start..at));
            let inside = std::iter::successors(fold, |fold| inner.folds.first_in(&(fold.end..at)))
                .take_while(|fold| fold.start < at)
                .find(|fold| at < fold.end);
            inside.map_or(at, |fold| fold.start) - start
        };
        self.lines.all[index] = Line::new(count, end - start, guess, cut);
    }

    /// Lays out a part of a line, unless it is already.
    pub(crate) fn shape(&mut self, desk: &mut Desk, line: usize, part: usize) {
        self.load(desk.inner, line);
        let start = desk.inner.text.line_start(line);
        let bends = {
            let range = &self.lines.get(line).parts[part].range;
            self.bends(desk.inner, start + range.start..start + range.end)
        };
        let looks: Vec<_> = bends
            .iter()
            .map(|(_, style)| self.run_look(desk.inner, *style))
            .collect();
        let tab = self.tab(desk.inner);
        let here = &mut self.lines.get_mut(line).parts;
        let whole = part + 1 == here.len();
        let composed = {
            let range = &here[part].range;
            composed(desk.inner, &(start + range.start..start + range.end), whole)
        };
        if let Some(shown) = &here[part].shown
            && shown.bends == bends
            && shown.composed == composed
        {
            return;
        }
        let range = here[part].range.clone();
        let room = self.look.wrap.then(|| self.metrics.text_width());
        let ahead = here.get(part + 1).map(|next| next.range.clone());
        // A wrapped line goes on in the next part, so look a little further to see where rows end.
        let more = match (&ahead, room) {
            (Some(next), Some(room)) => {
                let some = (room / self.metrics.digit * 3.0) as usize;
                let at = desk
                    .inner
                    .text
                    .floor(start + range.end + some.min(PART / 2));
                (at - start).min(next.end)
            }
            _ => range.end,
        };
        let (text, swaps) = written(desk.inner, start + range.start..start + more, whole, tab);
        let spans: Vec<TextSpan> = bends
            .iter()
            .zip(looks)
            .map(|((range, _), look)| TextSpan {
                range: swaps.to_shown(range.start)..swaps.to_shown(range.end),
                weight: look.weight,
                mono: false,
                italic: look.italic,
            })
            .collect();
        let style = self.room.expect("there is room to lay out in").style;
        let flow = desk.system.flow(&text, style, &spans, room);
        let mut rows = flow.rows();
        if more > range.end {
            let end = swaps.to_shown(range.end - range.start);
            let near = (1..rows - usize::from(rows > 2))
                .min_by_key(|&row| flow.range(row).start.abs_diff(end));
            if let Some(row) = near {
                let seam = range.start + swaps.to_own(flow.range(row).start);
                rows = row;
                here[part].range.end = seam;
                let next = &mut here[part + 1];
                if next.range.start != seam {
                    next.range.start = seam;
                    next.shown = None;
                }
            }
        }
        self.stamps += 1;
        let part = &mut here[part];
        part.rows = rows;
        part.width = flow.width(0);
        part.shown = Some(Box::new(Shown {
            flow,
            swaps,
            bends,
            composed,
            stamp: self.stamps,
            letters: None,
            tints: Tints::default(),
        }));
    }

    pub(crate) fn shown(&self, line: usize, part: usize) -> &Shown {
        self.lines.get(line).parts[part]
            .shown
            .as_ref()
            .expect("the part was laid out")
    }

    pub(crate) fn shown_mut(&mut self, line: usize, part: usize) -> &mut Shown {
        self.lines.get_mut(line).parts[part]
            .shown
            .as_mut()
            .expect("the part was laid out")
    }

    pub(crate) fn tab(&self, inner: &Inner) -> usize {
        usize::from(inner.manners.tab_width.max(1))
    }

    /// Lets go of the layouts of parts of a very long line that are out of sight.
    pub(crate) fn forget_parts(&mut self, line: usize, seen: Range<usize>) {
        let parts = &mut self.lines.get_mut(line).parts;
        let kept = seen.start.saturating_sub(2)..seen.end + 2;
        for (index, part) in parts.iter_mut().enumerate() {
            if !kept.contains(&index) {
                part.shown = None;
            }
        }
    }
}

/// What is being composed in a range, which has its end too if nothing of the line comes after it.
fn composed(inner: &Inner, range: &Range<usize>, whole: bool) -> Option<(usize, String)> {
    let caret = inner.carets.main().head;
    let composing = inner.composing.as_ref()?;
    (range.contains(&caret) || whole && caret == range.end)
        .then(|| (caret - range.start, composing.text.clone()))
}

fn written(inner: &Inner, range: Range<usize>, whole: bool, tab: usize) -> (String, Swaps) {
    let mut writer = Writer {
        shown: String::with_capacity(range.len() + 16),
        swaps: Vec::new(),
        start: range.start,
        column: 0,
        tab,
    };
    let caret = inner.carets.main().head;
    let mut composing = composed(inner, &range, whole);
    let mut at = range.start;
    while at < range.end || composing.is_some() {
        let fold = inner
            .folds
            .first_in(&(at..range.end))
            .filter(|fold| fold.start < range.end);
        let end = fold.as_ref().map_or(range.end, |fold| fold.start);
        if let Some((_, text)) = composing.take_if(|_| caret <= end) {
            writer.text(&inner.text, at..caret);
            writer.swap(caret..caret, &text, SwapKind::Composing);
            at = caret;
        }
        writer.text(&inner.text, at..end);
        at = end;
        if let Some(fold) = fold {
            writer.swap(fold.clone(), DOTS, SwapKind::Fold);
            at = fold.end;
        }
    }
    (writer.shown, Swaps(writer.swaps))
}
