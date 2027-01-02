use std::hash::BuildHasher;
use std::ops::Range;
use std::sync::Mutex;

use foldhash::fast::FixedState;

use super::words::is_word;
use crate::document::{Caret, Carets, Edit, Inner, Kind, Text};

/// What typed characters are closed with.
const PAIRS: [(char, char); 6] = [
    ('(', ')'),
    ('[', ']'),
    ('{', '}'),
    ('"', '"'),
    ('\'', '\''),
    ('`', '`'),
];

/// A number for the text that was copied last, if that was whole lines.
static WHOLE_LINES: Mutex<Option<u64>> = Mutex::new(None);

fn print(text: &str) -> u64 {
    FixedState::default().hash_one(text)
}

/// What happens at one caret: a range gets other text, and then this much of that is selected.
pub(super) struct Change {
    pub(super) range: Range<usize>,
    pub(super) text: String,
    pub(super) select: Range<usize>,
}

impl Change {
    /// Puts text in the place of a range and goes behind it.
    pub(super) fn put(range: Range<usize>, text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            range,
            select: text.len()..text.len(),
            text,
        }
    }

    fn stay(caret: Caret) -> Self {
        Self {
            range: caret.head..caret.head,
            text: String::new(),
            select: 0..0,
        }
    }
}

impl Inner {
    /// Makes a change at every caret.
    pub(super) fn change(&mut self, kind: Kind, mut change: impl FnMut(&Text, Caret) -> Change) {
        if self.manners.read_only {
            return;
        }
        let mut edits = Vec::with_capacity(self.carets.all().len());
        let mut carets = Vec::with_capacity(self.carets.all().len());
        let (mut end, mut added, mut removed) = (0, 0, 0);
        for &caret in self.carets.all() {
            let Change {
                mut range,
                text,
                select,
            } = change(&self.text, caret);
            range = range.start.max(end)..range.end.max(end);
            end = range.end;
            let start = range.start + added - removed;
            carets.push(Caret::new(start + select.start, start + select.end));
            added += text.len();
            removed += range.len();
            edits.push(Edit { range, text });
        }
        let carets = Carets::new(carets, self.carets.main_index());
        self.edit(kind, edits, Some(carets));
    }

    /// Puts text at every caret as it is. With as many lines as there are carets, each gets one.
    pub(crate) fn insert(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n");
        let count = self.carets.all().len();
        let lines: Vec<&str> = text.split('\n').collect();
        if count > 1 && lines.len() == count {
            let mut lines = lines.into_iter();
            self.change(Kind::Replace, |_, caret| {
                Change::put(caret.range(), lines.next().expect("a line for every caret"))
            });
        } else {
            self.change(Kind::Replace, |_, caret| {
                Change::put(caret.range(), text.clone())
            });
        }
    }

    /// Puts lines that were copied whole above those with carets in them.
    fn insert_lines(&mut self, text: &str) {
        self.change(Kind::Replace, |now, caret| {
            let start = now.line_start(now.line_at(caret.head));
            Change {
                range: start..start,
                text: text.to_owned(),
                select: text.len() + caret.head - start..text.len() + caret.head - start,
            }
        });
    }

    /// Types text, which may close brackets and goes over those that were closed before.
    pub(crate) fn type_text(&mut self, text: &str) {
        let mut characters = text.chars();
        let single = characters.next().filter(|_| characters.next().is_none());
        if let Some(typed) = single
            && (self.goes_over(typed) || self.closes(typed))
        {
            return;
        }
        let selects = self.carets.all().iter().any(|caret| !caret.is_empty());
        let parts = selects || text.starts_with(char::is_whitespace);
        if parts {
            self.end_step();
        }
        self.change(Kind::Type, |_, caret| {
            Change::put(caret.range(), text.to_owned())
        });
        if single.is_some_and(|typed| PAIRS[..3].iter().any(|&(_, close)| close == typed)) {
            self.align_closing();
        }
    }

    fn goes_over(&mut self, typed: char) -> bool {
        let over = self.carets.all().iter().all(|caret| {
            caret.is_empty()
                && self.closing.contains(&caret.head)
                && self.text.char_after(caret.head) == Some(typed)
        });
        if over {
            let heads: Vec<usize> = self.carets.all().iter().map(|caret| caret.head).collect();
            self.closing.retain(|at| !heads.contains(at));
            self.place(
                self.carets
                    .map(|caret| Caret::at(caret.head + typed.len_utf8())),
            );
        }
        over
    }

    fn closes(&mut self, typed: char) -> bool {
        let Some(&(open, close)) = PAIRS
            .iter()
            .find(|(open, _)| *open == typed && self.manners.close_brackets)
        else {
            return false;
        };
        let text = &self.text;
        let fits = |caret: &Caret| {
            if !caret.is_empty() {
                return true;
            }
            let (before, after) = (text.char_before(caret.head), text.char_after(caret.head));
            let quote = open == close;
            after.is_none_or(|after| {
                after.is_whitespace()
                    || PAIRS[..3].iter().any(|pair| pair.1 == after)
                    || ",;:".contains(after)
            }) && !(quote && before.is_some_and(|before| is_word(before) || before == open))
        };
        if !self.carets.all().iter().all(fits) {
            return false;
        }
        self.change(Kind::Replace, |text, caret| {
            let inside = text.slice(caret.range());
            let (from, to) = (open.len_utf8(), open.len_utf8() + inside.len());
            Change {
                range: caret.range(),
                text: format!("{open}{inside}{close}"),
                select: if caret.head < caret.anchor {
                    to..from
                } else {
                    from..to
                },
            }
        });
        let empty = self.carets.all().iter().filter(|caret| caret.is_empty());
        self.closing.extend(empty.map(|caret| caret.head));
        true
    }

    /// Removes what is selected, or else what `range` says.
    pub(super) fn erase(&mut self, range: impl Fn(&Text, usize) -> Range<usize>) {
        let selects = self.carets.all().iter().any(|caret| !caret.is_empty());
        let kind = if selects { Kind::Replace } else { Kind::Erase };
        self.change(kind, |text, caret| {
            if caret.is_empty() {
                Change::put(range(text, caret.head), "")
            } else if selects {
                Change::put(caret.range(), "")
            } else {
                Change::stay(caret)
            }
        });
    }

    /// Erases a character, both of an empty pair of brackets, or an indent at once.
    pub(super) fn erase_before(&mut self) {
        let closes = self.manners.close_brackets;
        let unit = self.indent_width();
        self.erase(move |text, at| {
            let (before, after) = (text.char_before(at), text.char_after(at));
            if closes
                && PAIRS
                    .iter()
                    .any(|&(open, close)| (Some(open), Some(close)) == (before, after))
            {
                return at - 1..at + 1;
            }
            let start = text.line_start(text.line_at(at));
            if let Some(unit) = unit
                && at - start <= 1024
                && at > start
                && text
                    .pieces(start..at)
                    .all(|piece| piece.bytes().all(|byte| byte == b' '))
            {
                return at - ((at - start - 1) % unit + 1)..at;
            }
            text.before(at)..at
        });
    }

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

    pub(crate) fn selected_text(&self) -> String {
        let selected: Vec<String> = self
            .carets
            .all()
            .iter()
            .filter(|caret| !caret.is_empty())
            .map(|caret| self.text.slice(caret.range()))
            .collect();
        selected.join("\n")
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
