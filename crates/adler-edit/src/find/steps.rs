use std::ops::Range;

use super::matcher::Matcher;
use crate::document::{Caret, Carets, Document, Edit, Inner, Kind, Text};

/// Selecting every place something is at stops after this many.
const MOST_CARETS: usize = 10_000;

fn first_in(matcher: &Matcher, text: &Text, range: Range<usize>) -> Option<Range<usize>> {
    let mut first = None;
    matcher.each(text, range, |hit| {
        first = Some(hit);
        false
    });
    first
}

fn last_in(matcher: &Matcher, text: &Text, range: Range<usize>) -> Option<Range<usize>> {
    let mut last = None;
    matcher.each(text, range, |hit| {
        last = Some(hit);
        true
    });
    last
}

impl Inner {
    fn next_match(&self, from: usize) -> Option<Range<usize>> {
        let search = &self.search;
        let (matcher, matches) = (search.matcher()?, search.matches());
        let at = matches.partition_point(|hit| hit.start < from);
        if let Some(hit) = matches.get(at) {
            return Some(hit.clone());
        }
        let line = self.text.line_start(self.text.line_at(from));
        let beyond = search.known().max(line);
        first_in(matcher, &self.text, beyond..self.text.len())
            .filter(|hit| hit.start >= from)
            .or_else(|| matches.first().cloned())
            .or_else(|| first_in(matcher, &self.text, 0..from))
    }

    fn previous_match(&self, from: usize) -> Option<Range<usize>> {
        let search = &self.search;
        let (matcher, matches) = (search.matcher()?, search.matches());
        if from > search.known() {
            let line = self.text.line_end(self.text.line_at(from));
            let mut before = None;
            matcher.each(&self.text, search.known()..line, |hit| {
                let fits = hit.end <= from;
                if fits {
                    before = Some(hit);
                }
                fits
            });
            if before.is_some() {
                return before;
            }
        }
        let at = matches.partition_point(|hit| hit.end <= from);
        if let Some(before) = at.checked_sub(1) {
            return Some(matches[before].clone());
        }
        last_in(matcher, &self.text, search.known()..self.text.len())
            .or_else(|| matches.last().cloned())
    }

    fn select_match(&mut self, hit: Option<Range<usize>>) {
        if let Some(hit) = hit {
            self.place(Carets::one(Caret::new(hit.start, hit.end)));
        }
    }

    /// The text that is selected, or the word at the caret, to look for it elsewhere.
    fn wanted(&self) -> Range<usize> {
        let main = self.carets.main();
        if main.is_empty() {
            self.word_around(main.head)
        } else {
            main.range()
        }
    }

    /// Selects the next place that has the same text as what is selected, besides what is selected.
    pub(crate) fn add_next_same(&mut self) {
        let wanted = self.wanted();
        if self.carets.main().is_empty() {
            return self.place(self.carets.with(Caret::new(wanted.start, wanted.end)));
        }
        let Some(matcher) = Matcher::literal(&self.text.slice(wanted.clone())) else {
            return;
        };
        let taken =
            |hit: &Range<usize>| self.carets.all().iter().any(|caret| caret.range() == *hit);
        let mut next = None;
        for range in [wanted.end..self.text.len(), 0..wanted.start] {
            matcher.each(&self.text, range, |hit| {
                if !taken(&hit) {
                    next = Some(hit);
                }
                next.is_none()
            });
            if next.is_some() {
                break;
            }
        }
        if let Some(next) = next {
            self.place(self.carets.with(Caret::new(next.start, next.end)));
        }
    }

    /// Selects every place that has the same text as what is selected.
    pub(crate) fn select_same(&mut self) {
        let wanted = self.wanted();
        let Some(matcher) = Matcher::literal(&self.text.slice(wanted.clone())) else {
            return;
        };
        let mut all = Vec::new();
        matcher.each(&self.text, 0..self.text.len(), |hit| {
            all.push(hit);
            all.len() < MOST_CARETS
        });
        self.select_all_of(all, wanted.start);
    }

    fn select_all_of(&mut self, all: Vec<Range<usize>>, near: usize) {
        if all.is_empty() {
            return;
        }
        let main = all.iter().position(|hit| hit.start >= near).unwrap_or(0);
        let carets = all
            .into_iter()
            .map(|hit| Caret::new(hit.start, hit.end))
            .collect();
        self.place(Carets::new(carets, main));
    }
}

impl Matcher {
    pub(crate) fn literal(text: &str) -> Option<Self> {
        Self::new(&super::Query {
            text: text.to_owned(),
            match_case: true,
            ..super::Query::default()
        })
        .unwrap_or_default()
    }
}

impl Document {
    /// Selects the next match of what is searched for, and starts over at the end.
    pub fn find_next(&self) {
        self.act(|inner| {
            let hit = inner.next_match(inner.carets.main().end());
            inner.select_match(hit);
        });
    }

    pub fn find_previous(&self) {
        self.act(|inner| {
            let hit = inner.previous_match(inner.carets.main().start());
            inner.select_match(hit);
        });
    }

    /// Selects the first match from the caret on, which is the one it is at while someone goes on
    /// typing what to look for.
    pub fn find_here(&self) {
        self.act(|inner| {
            let hit = inner.next_match(inner.carets.main().start());
            inner.select_match(hit);
        });
    }

    /// Selects every match.
    pub fn select_matches(&self) {
        self.act(|inner| {
            let all: Vec<_> = inner
                .search
                .matches()
                .iter()
                .take(MOST_CARETS)
                .cloned()
                .collect();
            let near = inner.carets.main().start();
            inner.select_all_of(all, near);
        });
    }

    /// Puts something in the place of the match that is selected and goes on to the next one. In a
    /// pattern `$1` stands for its first group.
    pub fn replace(&self, with: &str) {
        self.act(|inner| {
            let selected = inner.carets.main().range();
            let text = &inner.text;
            let lines = text.line_start(text.line_at(selected.start))
                ..text.line_end(text.line_at(selected.end));
            let replacement = inner.search.matcher().and_then(|matcher| {
                matcher
                    .replacements(text, lines, with)
                    .into_iter()
                    .find(|(range, _)| *range == selected)
            });
            if let Some((range, text)) = replacement.filter(|_| !inner.manners.read_only) {
                let end = range.start + text.len();
                let after = Carets::one(Caret::at(end));
                inner.edit(Kind::Replace, vec![Edit::new(range, text)], Some(after));
            }
            let hit = inner.next_match(inner.carets.main().end());
            inner.select_match(hit);
        });
    }

    /// Replaces every match, as one step to undo. Returns how many there were.
    pub fn replace_all(&self, with: &str) -> usize {
        self.act(|inner| {
            let Some(matcher) = inner.search.matcher().filter(|_| !inner.manners.read_only) else {
                return 0;
            };
            let edits: Vec<Edit> = matcher
                .replacements(&inner.text, 0..inner.text.len(), with)
                .into_iter()
                .map(|(range, text)| Edit { range, text })
                .collect();
            let count = edits.len();
            inner.edit(Kind::Replace, edits, None);
            count
        })
    }
}
