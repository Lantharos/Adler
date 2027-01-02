use std::ops::Range;

use crate::document::{Caret, Inner};

const BRACKETS: [(u8, u8); 3] = [(b'(', b')'), (b'[', b']'), (b'{', b'}')];
/// How far away a bracket is looked for.
const REACH: usize = 256 * 1024;

/// The brackets at the caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Pair {
    Matched(Range<usize>, Range<usize>),
    Alone(Range<usize>),
}

impl Inner {
    /// Where the bracket is that belongs to the one at a place.
    pub(super) fn other(&self, at: usize) -> Option<usize> {
        let this = self.text.0.byte(at);
        let &(open, close) = BRACKETS
            .iter()
            .find(|&&(open, close)| this == open || this == close)?;
        let mut depth = 0_usize;
        let mut closes = |byte: u8, deeper: u8, back: u8| {
            if byte == deeper {
                depth += 1;
            } else if byte == back {
                depth -= 1;
            }
            depth == 0
        };
        if this == open {
            let end = (at + REACH).min(self.text.len());
            let found = self
                .text
                .0
                .byte_slice(self.text.floor(at)..self.text.floor(end))
                .bytes()
                .position(|byte| closes(byte, open, close))?;
            Some(at + found)
        } else {
            let start = self.text.floor(at.saturating_sub(REACH));
            let found = self
                .text
                .0
                .byte_slice(start..at + 1)
                .bytes()
                .rev()
                .position(|byte| closes(byte, close, open))?;
            Some(at - found)
        }
    }

    fn bracket_at(&self, at: usize) -> Option<usize> {
        let is_bracket = |at: usize| {
            let byte = self.text.0.byte(at);
            BRACKETS
                .iter()
                .any(|&(open, close)| byte == open || byte == close)
        };
        at.checked_sub(1)
            .filter(|&before| is_bracket(before))
            .or((at < self.text.len() && is_bracket(at)).then_some(at))
    }

    /// The bracket next to the main caret and the one that belongs to it.
    pub(crate) fn pair(&self) -> Option<Pair> {
        let main = self.carets.main();
        if !main.is_empty() {
            return None;
        }
        let at = self.bracket_at(main.head)?;
        Some(match self.other(at) {
            Some(other) => Pair::Matched(at..at + 1, other..other + 1),
            None => Pair::Alone(at..at + 1),
        })
    }

    pub(super) fn other_bracket(&mut self) {
        let carets = self.carets.map(|caret| {
            let other = self.bracket_at(caret.head).and_then(|at| {
                let other = self.other(at)?;
                let inside = at < caret.head;
                Some(if inside == (other < at) {
                    other
                } else {
                    other + 1
                })
            });
            other.map_or(caret, Caret::at)
        });
        self.place(carets);
    }
}
