use std::ops::Range;

use super::change::Moves;
use super::text::Text;

/// What is folded away, in order. A fold starts at the end of a line that stays, and ends where the
/// text shows again.
#[derive(Clone, Default)]
pub(crate) struct Folds {
    all: Vec<Range<usize>>,
    /// The folds that aren't inside another, as the lines they start and end in, and how many lines
    /// those before them hide.
    lines: Vec<(usize, usize, usize)>,
    /// Goes up when other lines are folded.
    pub(crate) version: u64,
}

impl Folds {
    pub(crate) fn add(&mut self, text: &Text, range: Range<usize>) {
        let at = self
            .all
            .partition_point(|fold| (fold.start, range.end) < (range.start, fold.end));
        if self.all.get(at) != Some(&range) {
            self.all.insert(at, range);
            self.version += 1;
            self.settle(text);
        }
    }

    pub(crate) fn set(&mut self, text: &Text, mut all: Vec<Range<usize>>) {
        all.sort_by_key(|fold| (fold.start, std::cmp::Reverse(fold.end)));
        self.all = all;
        self.version += 1;
        self.settle(text);
    }

    /// Opens the folds that hide any of these places. Says whether there were any.
    pub(super) fn open(
        &mut self,
        text: &Text,
        places: impl Iterator<Item = usize> + Clone,
    ) -> bool {
        let before = self.all.len();
        if before > 0 {
            self.all.retain(|fold| {
                !places
                    .clone()
                    .any(|place| fold.start < place && place < fold.end)
            });
        }
        let opened = self.all.len() != before;
        if opened {
            self.version += 1;
            self.settle(text);
        }
        opened
    }

    pub(crate) fn remove(&mut self, text: &Text, start: usize) {
        self.all.retain(|fold| fold.start != start);
        self.version += 1;
        self.settle(text);
    }

    pub(super) fn follow(&mut self, text: &Text, moves: &Moves) {
        if self.all.is_empty() {
            return;
        }
        let before = self.all.len();
        self.all.retain_mut(|fold| {
            let kept = !moves.touch(fold);
            *fold = moves.before(fold.start)..moves.after(fold.end);
            kept
        });
        self.version += u64::from(self.all.len() != before);
        self.settle(text);
    }

    fn settle(&mut self, text: &Text) {
        self.lines.clear();
        let (mut end, mut hidden) = (0, 0);
        for fold in &self.all {
            if fold.start < end {
                continue;
            }
            end = fold.end;
            let (first, last) = (text.line_at(fold.start), text.line_at(fold.end));
            hidden += last - first;
            match self.lines.last_mut() {
                Some((_, before, _)) if *before == first => *before = last,
                _ => self.lines.push((first, last, hidden + first - last)),
            }
        }
    }

    /// The outermost fold that starts in a range.
    pub(crate) fn first_in(&self, range: &Range<usize>) -> Option<Range<usize>> {
        let at = self.all.partition_point(|fold| fold.start < range.start);
        self.all
            .get(at)
            .filter(|fold| fold.start <= range.end)
            .cloned()
    }

    /// The outermost fold that hides a place.
    pub(crate) fn around(&self, at: usize) -> Option<Range<usize>> {
        let before = self.all.partition_point(|fold| fold.start < at);
        let mut folds = self.all[..before].iter();
        folds.find(|fold| at < fold.end).cloned()
    }

    /// How many lines folds hide before a line, and the line that shows it if it is hidden itself.
    pub(crate) fn above(&self, line: usize) -> (usize, usize) {
        let past = self.lines.partition_point(|&(first, ..)| first < line);
        match past.checked_sub(1).map(|last| self.lines[last]) {
            Some((first, last, before)) if line <= last => (before, first),
            Some((first, last, before)) => (before + last - first, line),
            None => (0, line),
        }
    }

    /// The line that is this many shown lines below the first.
    pub(crate) fn line_shown(&self, shown: usize) -> usize {
        let past = self
            .lines
            .partition_point(|&(first, _, before)| first - before < shown);
        match past.checked_sub(1).map(|last| self.lines[last]) {
            Some((first, last, before)) => shown + before + last - first,
            None => shown,
        }
    }

    pub(crate) fn hidden(&self) -> usize {
        self.lines
            .last()
            .map_or(0, |(first, last, before)| before + last - first)
    }
}
