use std::hash::BuildHasher;
use std::ops::Range;
use std::sync::Mutex;

use foldhash::fast::FixedState;

use super::typing::Change;
use crate::document::{Caret, Carets, Edit, Inner, Kind, Text};

/// A number for the text that was copied last, if that was whole lines.
static WHOLE_LINES: Mutex<Option<u64>> = Mutex::new(None);

fn print(text: &str) -> u64 {
    FixedState::default().hash_one(text)
}

/// What was selected at some moment, whatever happened to the document since.
#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    text: Text,
    ranges: Vec<Range<usize>>,
}

impl Selection {
    /// What was selected at every caret, in lines of their own.
    pub fn text(&self) -> String {
        let selected: Vec<String> = self
            .ranges
            .iter()
            .map(|range| self.text.slice(range.clone()))
            .collect();
        selected.join("\n")
    }
}

impl Inner {
    /// What to copy: what is selected, or whole lines when nothing is and this is code. Says which.
    fn copied(&self) -> Option<(String, bool)> {
        if self.carets.all().iter().any(|caret| !caret.is_empty()) {
            return Some((self.selected_text(), false));
        }
        self.manners.indent?;
        let text = &self.text;
        let lines = self.touched_lines();
        let copied = lines.iter().map(|&line| text.line(line) + "\n").collect();
        Some((copied, true))
    }

    pub(crate) fn selection(&self) -> Selection {
        let carets = self.carets.all().iter();
        Selection {
            text: self.text.clone(),
            ranges: carets
                .filter(|caret| !caret.is_empty())
                .map(Caret::range)
                .collect(),
        }
    }

    pub(crate) fn selected_text(&self) -> String {
        self.selection().text()
    }

    /// What goes to the clipboard, if there is something to copy.
    pub(crate) fn copy(&self) -> Option<String> {
        let (text, whole_lines) = self.copied()?;
        *WHOLE_LINES.lock().unwrap() = whole_lines.then(|| print(&text));
        Some(text)
    }

    /// Like [`copy`](Self::copy), and removes it.
    pub(crate) fn cut(&mut self) -> Option<String> {
        let text = self.copy()?;
        self.remove_copied();
        Some(text)
    }

    /// Puts in what was in the clipboard. Lines that were copied whole here go above those with carets.
    pub(crate) fn paste(&mut self, text: &str) {
        let whole_lines = *WHOLE_LINES.lock().unwrap() == Some(print(text));
        if whole_lines && self.carets.all().iter().all(Caret::is_empty) {
            self.insert_lines(text);
        } else {
            self.insert(text);
        }
    }

    fn remove_copied(&mut self) {
        if self.carets.all().iter().any(|caret| !caret.is_empty()) {
            self.change(Kind::Replace, |_, caret| Change::put(caret.range(), ""));
        } else if self.manners.indent.is_some() {
            self.delete_lines();
        }
    }

    /// Puts in text that was dropped at a place, and selects it.
    pub(crate) fn drop_text(&mut self, to: usize, text: &str) {
        let text = text.replace("\r\n", "\n");
        let carets = Carets::one(Caret::new(to, to + text.len()));
        self.edit(Kind::Replace, vec![Edit::new(to..to, text)], Some(carets));
    }

    /// Moves what is selected, or copies it, to a place outside of it.
    pub(crate) fn drop_selected(&mut self, to: usize, copy: bool) {
        let moved = self.selected_text();
        let inside = |caret: &Caret| caret.start() <= to && to <= caret.end();
        if moved.is_empty() || self.carets.all().iter().any(inside) {
            return;
        }
        let mut edits = vec![Edit::new(to..to, moved.clone())];
        let mut before = 0;
        if !copy {
            for caret in self.carets.all() {
                if caret.end() <= to {
                    before += caret.range().len();
                }
                edits.push(Edit::new(caret.range(), ""));
            }
        }
        let start = to - before;
        let carets = Carets::one(Caret::new(start, start + moved.len()));
        self.edit(Kind::Replace, edits, Some(carets));
    }
}
