use std::ops::Range;

use super::typing::Change;
use crate::document::{Composing, Document, Inner, Kind, Text};

/// An input method gets to see this much text on either side of the caret, in bytes.
const AROUND: usize = 2000;

/// The text around the main caret. Places in it count the units JavaScript counts text in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AroundCaret {
    pub text: String,
    pub caret: usize,
    pub anchor: usize,
}

fn bytes(text: &str, units: usize) -> usize {
    let text = Text::from(text);
    text.at_units(units)
}

impl Document {
    /// What an input method needs to know, unless nobody can write here.
    pub fn around_caret(&self) -> Option<AroundCaret> {
        self.quietly(|inner| {
            if inner.manners.read_only {
                return None;
            }
            let (text, main) = (&inner.text, inner.carets.main());
            let start = text.floor(main.head.saturating_sub(AROUND));
            let end = text.floor(main.head + AROUND);
            let units = |at: usize| text.units(at.clamp(start, end)) - text.units(start);
            Some(AroundCaret {
                text: text.slice(start..end),
                caret: units(main.head),
                anchor: units(main.anchor),
            })
        })
    }

    /// Does what an input method says, in this order: erases so much on either side of the carets, puts
    /// in `commit`, and shows `preedit` at the main caret until it is done with that. Lengths count the
    /// units JavaScript counts text in.
    pub fn compose(
        &self,
        [before, after]: [usize; 2],
        commit: &str,
        preedit: &str,
        marked: Option<Range<usize>>,
    ) {
        self.act(|inner| {
            if inner.manners.read_only {
                return;
            }
            if before + after > 0 {
                inner.erase_around(before, after);
            }
            if !commit.is_empty() {
                inner.type_text(commit);
            }
            let next = (!preedit.is_empty()).then(|| Composing {
                text: preedit.to_owned(),
                marked: marked.map(|range| bytes(preedit, range.start)..bytes(preedit, range.end)),
            });
            inner.show_composing(next);
        });
    }
}

impl Inner {
    fn erase_around(&mut self, before: usize, after: usize) {
        self.change(Kind::Erase, |text, caret| {
            let at = text.units(caret.head);
            let range = text.at_units(at.saturating_sub(before))..text.at_units(at + after);
            Change::put(range, "")
        });
    }

    fn show_composing(&mut self, next: Option<Composing>) {
        if self.composing == next {
            return;
        }
        if next.is_some() && !self.carets.main().is_empty() {
            self.change(Kind::Replace, |_, caret| Change::put(caret.range(), ""));
        }
        self.composing = next;
        self.follow += 1;
        self.touch();
    }
}
