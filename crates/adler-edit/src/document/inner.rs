use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

use super::carets::{Caret, Carets};
use super::change::{Edit, Moves, Splice, in_order, make};
use super::folds::Folds;
use super::history::{History, Kind};
use super::state::Manners;
use super::text::Text;
use crate::find::Search;
use crate::marks::{Runs, Spelling};

/// For this many edits the view can catch up without looking at the whole text again.
const RECENT: usize = 256;

/// Text an input method is still putting together, which shows at the caret and isn't in the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Composing {
    pub(crate) text: String,
    /// What of it is selected, or its caret when that is empty.
    pub(crate) marked: Option<Range<usize>>,
}

/// Everything a document is.
pub(crate) struct Inner {
    pub(crate) text: Text,
    /// Whether every line ended with a carriage return too, which `text` leaves out.
    pub(crate) returns: bool,
    /// Counts the edits.
    pub(crate) revision: u64,
    /// Counts everything that shows.
    pub(crate) touched: u64,
    /// Counts the times the view should bring the caret into sight.
    pub(crate) follow: u64,
    pub(crate) carets: Carets,
    pub(crate) folds: Folds,
    pub(crate) composing: Option<Composing>,
    pub(crate) manners: Manners,
    pub(crate) runs: Runs,
    pub(crate) search: Search,
    pub(crate) spelling: Spelling,
    /// The brackets and quotes that typing put behind the caret, which typing goes over again.
    pub(crate) closing: Vec<usize>,
    /// The first line on screen, and how often something else than the view chose it.
    pub(crate) first: usize,
    pub(crate) jump: u64,
    history: History,
    recent: VecDeque<Vec<Splice>>,
}

impl Inner {
    pub(super) fn new(text: &str) -> Self {
        let mut inner = Self {
            text: Text::default(),
            returns: false,
            revision: 0,
            touched: 0,
            follow: 0,
            carets: Carets::default(),
            folds: Folds::default(),
            composing: None,
            manners: Manners::default(),
            runs: Runs::default(),
            search: Search::default(),
            spelling: Spelling::default(),
            closing: Vec::new(),
            first: 0,
            jump: 0,
            history: History::new(),
            recent: VecDeque::new(),
        };
        inner.open(text);
        inner
    }

    /// Starts over with another text, as if the document had just been opened with it.
    pub(super) fn open(&mut self, text: &str) {
        self.returns = ends_with_returns(text);
        self.text = if self.returns {
            Text::from(text.replace("\r\n", "\n").as_str())
        } else {
            Text::from(text)
        };
        self.revision += 1;
        self.recent.clear();
        self.carets = Carets::default();
        self.folds = Folds::default();
        self.composing = None;
        self.closing.clear();
        self.history = History::new();
        self.runs.restart(self.revision, &self.text);
        self.search.restart();
        self.spelling.restart(self.revision);
        self.first = 0;
        self.jump += 1;
        self.touch();
    }

    pub(crate) fn touch(&mut self) {
        self.touched += 1;
    }

    /// What changed since a revision, unless that is too long ago.
    pub(crate) fn since(&self, revision: u64) -> Option<impl Iterator<Item = &Splice>> {
        let behind = (self.revision - revision) as usize;
        let first = self.recent.len().checked_sub(behind)?;
        Some(self.recent.range(first..).flatten())
    }

    /// Edits the text, and puts the carets where they go or where `carets` says.
    pub(crate) fn edit(&mut self, kind: Kind, edits: Vec<Edit>, carets: Option<Carets>) {
        let edits = in_order(&self.text, edits);
        if edits.is_empty() {
            if let Some(carets) = carets {
                self.place(carets);
            }
            return;
        }
        let before = self.carets.clone();
        let (undoing, moves) = self.make(&edits);
        self.carets = carets.unwrap_or_else(|| before.moved(&moves));
        self.history.add(kind, undoing, before, self.carets.clone());
        self.settle();
    }

    fn make(&mut self, edits: &[Edit]) -> (Vec<Edit>, Arc<Moves>) {
        let (undoing, splices) = make(&mut self.text, edits);
        let moves = Arc::new(Moves::new(edits, &undoing));
        self.revision += 1;
        self.folds.follow(&self.text, &moves);
        self.runs.follow(self.revision, &self.text, edits, &moves);
        self.spelling.follow(self.revision, &self.text, &moves);
        self.search.follow(&self.text, &moves, edits, &undoing);
        self.closing = self.closing.iter().map(|&at| moves.after(at)).collect();
        if self.recent.len() == RECENT {
            self.recent.pop_front();
        }
        self.recent.push_back(splices);
        (undoing, moves)
    }

    pub(crate) fn undo(&mut self) {
        self.travel(false);
    }

    pub(crate) fn redo(&mut self) {
        self.travel(true);
    }

    fn travel(&mut self, forward: bool) {
        let mut history = std::mem::take(&mut self.history);
        let turn = |edits: &[Edit]| self.make(edits).0;
        let carets = if forward {
            history.redo(turn)
        } else {
            history.undo(turn)
        };
        self.history = history;
        if let Some(carets) = carets {
            self.carets = carets;
            self.settle();
        }
    }

    /// Moves the carets.
    pub(crate) fn place(&mut self, carets: Carets) {
        let carets = carets.map(|caret| Caret {
            anchor: self.text.floor(caret.anchor),
            head: self.text.floor(caret.head),
            ..caret
        });
        if carets != self.carets {
            self.history.part();
        }
        self.carets = carets;
        self.settle();
    }

    fn settle(&mut self) {
        let carets = self.carets.clone();
        self.folds
            .open(&self.text, carets.all().iter().map(|caret| caret.head));
        let Self { closing, .. } = self;
        closing.retain(|&at| carets.all().iter().any(|caret| caret.head <= at));
        self.composing = None;
        self.follow += 1;
        self.touch();
    }

    /// Makes the next edit a step of its own to undo.
    pub(crate) fn end_step(&mut self) {
        self.history.part();
    }

    pub(crate) fn save(&mut self) {
        self.history.save();
        self.touch();
    }

    pub(crate) fn start_saving(&mut self) {
        self.history.start_saving();
        self.touch();
    }

    pub(crate) fn end_saving(&mut self, written: bool) {
        self.history.end_saving(written);
        self.touch();
    }

    pub(crate) fn is_saved(&self) -> bool {
        self.history.is_saved()
    }

    pub(crate) fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub(crate) fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// The lines that have something of a caret or selection in them, each once and in order.
    pub(crate) fn touched_lines(&self) -> Vec<usize> {
        let mut lines: Vec<usize> = Vec::new();
        for caret in self.carets.all() {
            let first = self.text.line_at(caret.start());
            let last = self.text.line_at(caret.end());
            let spare = last > first && caret.end() == self.text.line_start(last);
            let from = lines.last().map_or(first, |&line| first.max(line + 1));
            lines.extend(from..=last - usize::from(spare));
        }
        lines
    }
}

fn ends_with_returns(text: &str) -> bool {
    let mut breaks = text
        .as_bytes()
        .iter()
        .enumerate()
        .filter(|&(_, &byte)| byte == b'\n')
        .peekable();
    breaks.peek().is_some() && breaks.all(|(at, _)| at > 0 && text.as_bytes()[at - 1] == b'\r')
}
