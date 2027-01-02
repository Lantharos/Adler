use std::fmt;
use std::ops::Range;

use crop::Rope;

/// The text of a document at one moment. Cloning it costs nothing, however long it is, so it can go to
/// another thread while the document changes. Positions count bytes, and lines count from zero.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Text(pub(crate) Rope);

impl Text {
    pub fn len(&self) -> usize {
        self.0.byte_len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How many lines there are, which is one even without any text.
    pub fn lines(&self) -> usize {
        self.line_at(self.len()) + 1
    }

    pub fn line_at(&self, at: usize) -> usize {
        self.0.line_of_byte(at)
    }

    pub fn line_start(&self, line: usize) -> usize {
        self.0.byte_of_line(line)
    }

    /// Where a line ends, before what breaks it.
    pub fn line_end(&self, line: usize) -> usize {
        if line < self.0.line_len() {
            let next = self.line_start(line + 1);
            next - usize::from(self.0.byte(next - 1) == b'\n')
        } else {
            self.len()
        }
    }

    pub fn line_range(&self, line: usize) -> Range<usize> {
        self.line_start(line)..self.line_end(line)
    }

    pub fn line(&self, line: usize) -> String {
        self.slice(self.line_range(line))
    }

    pub fn slice(&self, range: Range<usize>) -> String {
        self.pieces(range).collect()
    }

    /// The text in a range, in the pieces it is kept in.
    pub fn pieces(&self, range: Range<usize>) -> impl DoubleEndedIterator<Item = &str> {
        self.0.byte_slice(range).chunks()
    }

    pub fn char_before(&self, at: usize) -> Option<char> {
        self.chars_before(at).next()
    }

    pub fn char_after(&self, at: usize) -> Option<char> {
        self.chars_after(at).next()
    }

    pub(crate) fn chars_before(&self, at: usize) -> impl Iterator<Item = char> {
        self.0.byte_slice(..at).chars().rev()
    }

    pub(crate) fn chars_after(&self, at: usize) -> impl Iterator<Item = char> {
        self.0.byte_slice(at..).chars()
    }

    /// Where the character before this place starts, as people see characters.
    pub(crate) fn before(&self, at: usize) -> usize {
        let start = self.line_start(self.line_at(at));
        if at == start {
            return at.saturating_sub(1);
        }
        let last = self.0.byte_slice(start..at).graphemes().next_back();
        at - last.map_or(0, |last| last.len())
    }

    /// Where the character after this place ends, as people see characters.
    pub(crate) fn after(&self, at: usize) -> usize {
        at + self
            .0
            .byte_slice(at..)
            .graphemes()
            .next()
            .map_or(0, |next| next.len())
    }

    /// The closest place at or before this one that isn't inside a character.
    pub(crate) fn floor(&self, at: usize) -> usize {
        let mut at = at.min(self.len());
        while !self.0.is_char_boundary(at) {
            at -= 1;
        }
        at
    }

    pub(crate) fn units(&self, at: usize) -> usize {
        self.0.utf16_code_unit_of_byte(at)
    }

    pub(crate) fn at_units(&self, units: usize) -> usize {
        self.floor(
            self.0
                .byte_of_utf16_code_unit(units.min(self.0.utf16_len())),
        )
    }

    pub(crate) fn part(&self, range: Range<usize>) -> Self {
        Self(self.0.byte_slice(range).into())
    }

    /// The spaces and tabs a line starts with.
    pub(crate) fn indent(&self, line: usize) -> String {
        self.chars_after(self.line_start(line))
            .take_while(|character| matches!(character, ' ' | '\t'))
            .collect()
    }

    pub(crate) fn is_blank(&self, line: usize) -> bool {
        self.pieces(self.line_range(line))
            .all(|piece| piece.trim().is_empty())
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self(Rope::from(text))
    }
}

impl fmt::Display for Text {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .chunks()
            .try_for_each(|piece| formatter.write_str(piece))
    }
}

impl fmt::Debug for Text {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, formatter)
    }
}
