use std::ops::Range;

use super::change::Moves;

/// A place to type at, and what is selected from there.
#[derive(Clone, Copy, Debug, Default)]
pub struct Caret {
    /// Where the selection starts.
    pub anchor: usize,
    /// Where the caret is.
    pub head: usize,
    /// Where between two rows of a wrapped line it stands at the end of the first one.
    pub(crate) ends_row: bool,
    /// How far from the left it wants to be when it moves up and down.
    pub(crate) goal: Option<f32>,
}

impl PartialEq for Caret {
    fn eq(&self, other: &Self) -> bool {
        (self.anchor, self.head) == (other.anchor, other.head)
    }
}

impl Caret {
    pub fn at(head: usize) -> Self {
        Self::new(head, head)
    }

    pub fn new(anchor: usize, head: usize) -> Self {
        Self {
            anchor,
            head,
            ..Self::default()
        }
    }

    pub fn start(&self) -> usize {
        self.anchor.min(self.head)
    }

    pub fn end(&self) -> usize {
        self.anchor.max(self.head)
    }

    pub fn range(&self) -> Range<usize> {
        self.start()..self.end()
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    fn joined(self, other: Self) -> Self {
        let (start, end) = (self.start().min(other.start()), self.end().max(other.end()));
        if other.head < other.anchor || (other.is_empty() && self.head < self.anchor) {
            Self::new(end, start)
        } else {
            Self::new(start, end)
        }
    }
}

/// All the carets of a document, in order. One of them is the main one, which the view follows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Carets {
    all: Vec<Caret>,
    main: usize,
}

impl Default for Carets {
    fn default() -> Self {
        Self::one(Caret::default())
    }
}

impl Carets {
    pub(crate) fn one(caret: Caret) -> Self {
        Self {
            all: vec![caret],
            main: 0,
        }
    }

    /// Puts carets in order and joins those that touch.
    pub(crate) fn new(all: Vec<Caret>, main: usize) -> Self {
        let mut all: Vec<(Caret, bool)> = all
            .into_iter()
            .enumerate()
            .map(|(index, caret)| (caret, index == main))
            .collect();
        all.sort_by_key(|(caret, _)| (caret.start(), caret.end()));
        let mut joined: Vec<Caret> = Vec::with_capacity(all.len());
        let mut main = 0;
        for (caret, is_main) in all {
            match joined.last_mut() {
                Some(last)
                    if caret.start() < last.end()
                        || (caret.start() == last.end()
                            && (caret.is_empty() || last.is_empty())) =>
                {
                    *last = last.joined(caret);
                }
                _ => joined.push(caret),
            }
            if is_main {
                main = joined.len() - 1;
            }
        }
        if joined.is_empty() {
            return Self::default();
        }
        Self { all: joined, main }
    }

    pub(crate) fn all(&self) -> &[Caret] {
        &self.all
    }

    pub(crate) fn main(&self) -> Caret {
        self.all[self.main]
    }

    pub(crate) fn main_index(&self) -> usize {
        self.main
    }

    pub(crate) fn only_main(&self) -> Self {
        Self::one(self.main())
    }

    pub(crate) fn with(&self, caret: Caret) -> Self {
        let mut all = self.all.clone();
        all.push(caret);
        let main = all.len() - 1;
        Self::new(all, main)
    }

    /// Without the one at this index, unless it is the only one.
    pub(crate) fn without(&self, index: usize) -> Self {
        let mut all = self.all.clone();
        if all.len() > 1 {
            all.remove(index);
        }
        let main = all.len() - 1;
        Self { all, main }
    }

    pub(crate) fn map(&self, change: impl FnMut(Caret) -> Caret) -> Self {
        Self::new(self.all.iter().copied().map(change).collect(), self.main)
    }

    pub(super) fn moved(&self, moves: &Moves) -> Self {
        self.map(|caret| {
            if caret.is_empty() {
                Caret::at(moves.after(caret.head))
            } else if caret.head > caret.anchor {
                Caret::new(moves.after(caret.anchor), moves.before(caret.head))
            } else {
                Caret::new(moves.before(caret.anchor), moves.after(caret.head))
            }
        })
    }
}
