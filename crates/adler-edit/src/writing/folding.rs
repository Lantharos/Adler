use std::ops::Range;

use crate::document::Inner;

/// How many blank lines there may be before what a line has inside.
const BLANK: usize = 64;

impl Inner {
    fn next_written(&self, line: usize, most: usize) -> Option<usize> {
        (line + 1..self.text.lines())
            .take(most)
            .find(|&line| !self.text.is_blank(line))
    }

    /// Whether the lines after this one are further in, so that it can fold them away.
    pub(crate) fn can_fold(&self, line: usize) -> bool {
        !self.text.is_blank(line)
            && self
                .next_written(line, BLANK)
                .is_some_and(|next| self.columns_of(next) > self.columns_of(line))
    }

    /// What a line folds away: everything after it that is further in, up to the bracket that closes it.
    fn foldable(&self, line: usize) -> Option<Range<usize>> {
        if !self.can_fold(line) {
            return None;
        }
        let depth = self.columns_of(line);
        let (mut last, mut after) = (line, None);
        for next in line + 1..self.text.lines() {
            if self.text.is_blank(next) {
                continue;
            }
            if self.columns_of(next) <= depth {
                after = Some(next);
                break;
            }
            last = next;
        }
        let start = self.text.line_end(line);
        let closing = after.filter(|&after| {
            self.columns_of(after) == depth
                && self
                    .text
                    .char_before(start)
                    .is_some_and(|before| "([{".contains(before))
                && self
                    .text
                    .char_after(self.text.line_start(after) + self.text.indent(after).len())
                    .is_some_and(|next| ")]}".contains(next))
        });
        Some(match closing {
            Some(after) => start..self.text.line_start(after) + self.text.indent(after).len(),
            None => start..self.text.line_end(last),
        })
    }

    pub(crate) fn fold(&mut self, range: Range<usize>) {
        let range = self.text.floor(range.start)..self.text.floor(range.end);
        if range.is_empty() {
            return;
        }
        self.folds.add(&self.text, range.clone());
        let hidden = |at: usize| range.start < at && at < range.end;
        if self.carets.all().iter().any(|caret| hidden(caret.head)) {
            let carets = self.carets.map(|mut caret| {
                for at in [&mut caret.anchor, &mut caret.head] {
                    if hidden(*at) {
                        *at = range.start;
                    }
                }
                caret
            });
            self.place(carets);
        }
        self.touch();
    }

    /// Folds away what belongs to a line, or shows it again.
    pub(crate) fn toggle_fold(&mut self, line: usize) {
        let shown = self.text.line_range(line);
        if let Some(fold) = self.folds.first_in(&shown) {
            self.unfold(fold.start);
        } else if let Some(range) = self.foldable(line) {
            self.fold(range);
        }
    }

    pub(crate) fn unfold(&mut self, start: usize) {
        self.folds.remove(&self.text, start);
        self.touch();
    }

    /// Folds the innermost thing around the main caret.
    pub(super) fn fold_here(&mut self) {
        let caret = self.text.line_at(self.carets.main().head);
        let mut depth = usize::MAX;
        for line in (0..=caret).rev() {
            if self.text.is_blank(line) || self.columns_of(line) >= depth {
                continue;
            }
            depth = self.columns_of(line);
            let fold = self.foldable(line);
            let open = self.folds.first_in(&self.text.line_range(line)).is_none();
            if let Some(range) = fold.filter(|fold| open && self.text.line_at(fold.end) >= caret) {
                return self.fold(range);
            }
        }
    }

    pub(super) fn unfold_here(&mut self) {
        for line in self.touched_lines() {
            if let Some(fold) = self.folds.first_in(&self.text.line_range(line)) {
                self.folds.remove(&self.text, fold.start);
            }
        }
        self.touch();
    }

    pub(super) fn fold_all(&mut self) {
        let mut all = Vec::new();
        let mut line = 0;
        while line < self.text.lines() {
            match self.foldable(line) {
                Some(fold) => {
                    line = self.text.line_at(fold.end) + 1;
                    all.push(fold);
                }
                None => line += 1,
            }
        }
        let hides = |at: usize| {
            all.iter()
                .find(|fold| fold.start < at && at < fold.end)
                .map(|fold| fold.start)
        };
        let carets = self.carets.map(|mut caret| {
            caret.head = hides(caret.head).unwrap_or(caret.head);
            caret.anchor = hides(caret.anchor).unwrap_or(caret.anchor);
            caret
        });
        self.place(carets);
        self.folds.set(&self.text, all);
        self.touch();
    }

    pub(super) fn unfold_all(&mut self) {
        self.folds.set(&self.text, Vec::new());
        self.touch();
    }
}
