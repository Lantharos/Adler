use std::ops::Range;
use std::time::{Duration, Instant};

use super::matcher::{Matcher, Query};
use crate::document::{Document, Edit, Moves, Text, WeakDocument};

/// Matches beyond these are neither counted nor kept.
const MOST: usize = 100_000;
/// Texts up to this long are searched right away.
const SHORT: usize = 256 * 1024;
/// How often a long search says what it has found so far.
const NEWS: Duration = Duration::from_millis(60);
/// How long the typing has to pause before a long text is searched again.
const PAUSE: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Progress {
    #[default]
    Done,
    Going,
    /// An edit changed too much to go on with what was found.
    Stale,
}

/// What is searched for in a document, and where it was found.
#[derive(Default)]
pub(crate) struct Search {
    query: Query,
    matcher: Option<Matcher>,
    bad_pattern: bool,
    matches: Vec<Range<usize>>,
    /// Up to where the text was searched.
    known: usize,
    progress: Progress,
    /// Whether someone just asked for it, rather than an edit.
    asked: bool,
    /// Tells the search that is going on from those before it.
    turn: u64,
    /// Goes up when other matches are known.
    pub(crate) version: u64,
}

pub(crate) struct SearchState {
    pub(crate) count: usize,
    pub(crate) current: usize,
    pub(crate) searching: bool,
    pub(crate) bad_pattern: bool,
}

impl Search {
    pub(crate) fn restart(&mut self) {
        self.matches.clear();
        self.known = 0;
        self.turn += 1;
        self.version += 1;
        self.progress = if self.matcher.is_some() {
            Progress::Stale
        } else {
            Progress::Done
        };
    }

    pub(crate) fn matcher(&self) -> Option<&Matcher> {
        self.matcher.as_ref()
    }

    pub(crate) fn matches(&self) -> &[Range<usize>] {
        &self.matches
    }

    pub(crate) fn known(&self) -> usize {
        self.known
    }

    pub(crate) fn state(&self, selected: Range<usize>) -> SearchState {
        let current = self
            .matches
            .binary_search_by_key(&(selected.start, selected.end), |hit| (hit.start, hit.end))
            .map_or(0, |index| index + 1);
        SearchState {
            count: self.matches.len(),
            current,
            searching: self.progress != Progress::Done,
            bad_pattern: self.bad_pattern,
        }
    }

    /// The matches in a range of lines, whether the search came by there yet or not.
    pub(crate) fn within(&self, text: &Text, range: Range<usize>) -> Vec<Range<usize>> {
        let Some(matcher) = &self.matcher else {
            return Vec::new();
        };
        if range.end <= self.known || matcher.crosses() {
            let first = self.matches.partition_point(|hit| hit.end <= range.start);
            return self.matches[first..]
                .iter()
                .take_while(|hit| hit.start < range.end)
                .cloned()
                .collect();
        }
        let mut found = Vec::new();
        matcher.each(text, range, |hit| {
            found.push(hit);
            true
        });
        found
    }

    /// Keeps the matches right after an edit by looking only at the lines it changed.
    pub(crate) fn follow(&mut self, text: &Text, moves: &Moves, edits: &[Edit], undoing: &[Edit]) {
        let Some(matcher) = &self.matcher else {
            return;
        };
        let inserted: usize = edits.iter().map(|edit| edit.text.len()).sum();
        if self.progress != Progress::Done
            || matcher.crosses()
            || inserted > SHORT
            || self.known < text.len() && self.matches.len() >= MOST
        {
            return self.restart();
        }
        self.matches.retain_mut(|hit| {
            let kept = !moves.touch(hit);
            *hit = moves.after(hit.start)..moves.before(hit.end);
            kept
        });
        let mut looked = 0;
        for undo in undoing {
            let first = text.line_start(text.line_at(undo.range.start)).max(looked);
            let last = text.line_end(text.line_at(undo.range.end));
            if first >= last {
                continue;
            }
            looked = last;
            let from = self.matches.partition_point(|hit| hit.start < first);
            let to = self.matches.partition_point(|hit| hit.start < last);
            let mut found = Vec::new();
            matcher.each(text, first..last, |hit| {
                found.push(hit);
                true
            });
            self.matches.splice(from..to, found);
        }
        self.known = text.len();
        self.version += 1;
    }

    /// Starts to look for something else.
    fn look(&mut self, query: Query) {
        self.query = query;
        let matcher = Matcher::new(&self.query);
        self.bad_pattern = matcher.is_err();
        self.matcher = matcher.unwrap_or_default();
        self.restart();
        self.asked = true;
    }

    /// Searches the text again if it has to be. Returns what has to go on elsewhere.
    pub(crate) fn resume(&mut self, text: &Text) -> Option<Errand> {
        if self.progress != Progress::Stale {
            return None;
        }
        let asked = std::mem::take(&mut self.asked);
        let matcher = self.matcher.clone()?;
        if text.len() > SHORT {
            self.progress = Progress::Going;
            return Some(Errand {
                turn: self.turn,
                matcher,
                text: text.clone(),
                asked,
            });
        }
        let matches = &mut self.matches;
        matcher.each(text, 0..text.len(), |hit| {
            matches.push(hit);
            matches.len() < MOST
        });
        self.known = text.len();
        self.progress = Progress::Done;
        None
    }
}

/// A search through a long text, on a thread of its own.
pub(crate) struct Errand {
    turn: u64,
    matcher: Matcher,
    text: Text,
    asked: bool,
}

impl Errand {
    pub(crate) fn start(self, document: WeakDocument) {
        std::thread::Builder::new()
            .name("search".into())
            .spawn(move || self.run(&document))
            .expect("a thread can start");
    }

    fn run(self, document: &WeakDocument) {
        if !self.asked {
            std::thread::sleep(PAUSE);
            if !self.tell(document, &mut Vec::new(), 0, false) {
                return;
            }
        }
        let (mut found, mut count, mut told) = (Vec::new(), 0, Instant::now());
        for (start, block) in self.matcher.blocks(&self.text, 0..self.text.len()) {
            self.matcher
                .each(&Text::from(block.as_str()), 0..block.len(), |hit| {
                    found.push(start + hit.start..start + hit.end);
                    count += 1;
                    count < MOST
                });
            if count >= MOST {
                break;
            }
            if told.elapsed() >= NEWS {
                told = Instant::now();
                if !self.tell(document, &mut found, start + block.len(), false) {
                    return;
                }
            }
        }
        let known = match found.last() {
            Some(last) if count >= MOST => last.end,
            _ => self.text.len(),
        };
        self.tell(document, &mut found, known, true);
    }

    /// Hands over what was found. Says whether that is still wanted.
    fn tell(
        &self,
        document: &WeakDocument,
        found: &mut Vec<Range<usize>>,
        known: usize,
        done: bool,
    ) -> bool {
        let Some(document) = document.upgrade() else {
            return false;
        };
        document.act(|inner| {
            let search = &mut inner.search;
            if search.turn != self.turn {
                return false;
            }
            search.matches.append(found);
            search.known = known;
            search.version += 1;
            if done {
                search.progress = Progress::Done;
            }
            inner.touch();
            true
        })
    }
}

impl Document {
    /// Looks for something in the whole document and marks where it is. An empty query stops that.
    pub fn find(&self, query: Query) {
        self.act(|inner| {
            if inner.search.query != query {
                inner.search.look(query);
                inner.touch();
            }
        });
    }
}
