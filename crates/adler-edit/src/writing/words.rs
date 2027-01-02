use std::ops::Range;

use crate::document::{Inner, Text};

/// Words further than this from a place aren't looked for.
const LONGEST: usize = 64 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Space,
    Mark,
    Word,
}

fn sort(character: char) -> Sort {
    if character.is_whitespace() {
        Sort::Space
    } else if character != '_' && character.is_ascii_punctuation()
        || matches!(character, '\u{2010}'..='\u{2027}' | '\u{3001}'..='\u{3011}' | '«' | '»' | '¿' | '¡')
    {
        Sort::Mark
    } else {
        Sort::Word
    }
}

pub(crate) fn is_word(character: char) -> bool {
    sort(character) == Sort::Word
}

/// How long spaces and then what is behind them are, in bytes, on one line.
fn past(characters: impl Iterator<Item = char>) -> usize {
    let mut kind = Sort::Space;
    characters
        .take(LONGEST)
        .take_while(|&character| {
            let next = sort(character);
            let goes_on = character != '\n' && (next == kind || kind == Sort::Space);
            kind = next;
            goes_on
        })
        .map(char::len_utf8)
        .sum()
}

impl Text {
    /// Where a word to the left starts.
    pub(crate) fn word_before(&self, at: usize) -> usize {
        match past(self.chars_before(at)) {
            0 => self.before(at),
            length => at - length,
        }
    }

    /// Where a word to the right ends.
    pub(crate) fn word_after(&self, at: usize) -> usize {
        match past(self.chars_after(at)) {
            0 => self.after(at),
            length => at + length,
        }
    }

    /// The characters of one sort around a place, with words before spaces and marks.
    pub(crate) fn word_around(&self, at: usize) -> Range<usize> {
        let sides = [self.char_before(at), self.char_after(at)];
        let sides = sides.map(|side| side.filter(|&side| side != '\n').map(sort));
        let kind = match sides {
            [Some(Sort::Word), _] | [_, Some(Sort::Word)] => Sort::Word,
            [_, Some(after)] => after,
            [Some(before), None] => before,
            [None, None] => return at..at,
        };
        let same = |character: &char| *character != '\n' && sort(*character) == kind;
        let length = |characters: &mut dyn Iterator<Item = char>| -> usize {
            characters
                .take(LONGEST)
                .take_while(same)
                .map(char::len_utf8)
                .sum()
        };
        at - length(&mut self.chars_before(at))..at + length(&mut self.chars_after(at))
    }

    /// Where the next line starts, or where the text ends.
    pub(crate) fn line_past(&self, line: usize) -> usize {
        if line + 1 < self.lines() {
            self.line_start(line + 1)
        } else {
            self.len()
        }
    }
}

impl Inner {
    pub(crate) fn word_around(&self, at: usize) -> Range<usize> {
        self.text.word_around(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_end_at_marks_and_lines() {
        let text = Text::from("let größe = a.b();\n  next");
        let mut at = 0;
        let mut ends = Vec::new();
        while at < text.len() {
            at = text.word_after(at);
            ends.push(at);
        }
        let stops: Vec<String> = std::iter::once(0)
            .chain(ends.iter().copied())
            .zip(ends.iter().copied())
            .map(|(from, to)| text.slice(from..to))
            .collect();
        assert_eq!(
            stops,
            ["let", " größe", " =", " a", ".", "b", "();", "\n", "  next"]
        );
        while at > 0 {
            at = text.word_before(at);
        }
        assert_eq!(text.slice(text.word_around(6)), "größe");
        assert_eq!(text.slice(text.word_around(18)), "();");
    }
}
