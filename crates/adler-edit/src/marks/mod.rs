//! What is found out about the text on other threads: its colours and its spelling.

mod runs;
mod spelling;

use std::ops::Range;
use std::sync::Arc;

use crate::document::Moves;

pub(crate) use runs::Runs;
pub use runs::{Found, Highlighter};
pub(crate) use spelling::Spelling;

/// Things that belong to ranges of the text around what is on screen. They move along with edits until
/// someone has looked at the new text.
pub(crate) struct Marks<T> {
    items: Vec<(Range<usize>, T)>,
    /// What was looked at, and up to where someone is looking.
    known: Range<usize>,
    wanted: Range<usize>,
    revision: u64,
    /// What happened since the oldest answer that may still come.
    moves: Vec<(u64, Arc<Moves>)>,
    /// Goes up when other things are known.
    pub(crate) version: u64,
}

impl<T> Default for Marks<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            known: 0..0,
            wanted: 0..0,
            revision: 0,
            moves: Vec::new(),
            version: 0,
        }
    }
}

fn moved(moves: &Moves, range: &Range<usize>) -> Range<usize> {
    moves.after(range.start)..moves.after(range.end)
}

fn holds(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

impl<T> Marks<T> {
    fn restart(&mut self, revision: u64) {
        *self = Self {
            revision,
            version: self.version + 1,
            ..Self::default()
        };
    }

    fn follow(&mut self, revision: u64, moves: &Arc<Moves>) {
        self.revision = revision;
        self.known = moves.before(self.known.start)..moves.after(self.known.end);
        self.wanted = moves.before(self.wanted.start)..moves.after(self.wanted.end);
        for (range, _) in &mut self.items {
            *range = moved(moves, range);
        }
        self.items.retain(|(range, _)| !range.is_empty());
        self.moves.push((revision, moves.clone()));
    }

    /// Says what to look at, if nobody is looking at all of this yet: more than that, so that
    /// scrolling a little further needs nothing new.
    fn want(&mut self, shown: &Range<usize>, most: usize) -> Option<Range<usize>> {
        if holds(&self.known, shown) || holds(&self.wanted, shown) {
            return None;
        }
        let more = shown.len().max(2048);
        self.wanted = shown.start.saturating_sub(more)..(shown.end + more).min(most);
        Some(self.wanted.clone())
    }

    /// Takes what someone found in a range at a revision.
    fn take(&mut self, revision: u64, mut range: Range<usize>, mut items: Vec<(Range<usize>, T)>) {
        if revision < self.revision
            && self
                .moves
                .first()
                .is_none_or(|(first, _)| *first > revision + 1)
        {
            return;
        }
        for (_, moves) in self.moves.iter().filter(|(later, _)| *later > revision) {
            range = moves.before(range.start)..moves.after(range.end);
            for (range, _) in &mut items {
                *range = moved(moves, range);
            }
        }
        self.moves.retain(|(later, _)| *later > revision);
        self.items = items;
        self.known = range;
        self.version += 1;
    }

    /// The things in a range, in order.
    pub(crate) fn within(&self, range: Range<usize>) -> impl Iterator<Item = &(Range<usize>, T)> {
        let first = self
            .items
            .partition_point(|(item, _)| item.end <= range.start);
        self.items[first..]
            .iter()
            .take_while(move |(item, _)| item.start < range.end)
    }
}
