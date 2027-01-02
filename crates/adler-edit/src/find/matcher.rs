use std::ops::Range;

use regex::{Regex, RegexBuilder};
use regex_syntax::hir::{Class, Hir, HirKind};

use crate::document::Text;

/// How much of the text is looked at in one go.
const BLOCK: usize = 64 * 1024;

/// What to look for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    /// Whether `text` is a regular expression.
    pub pattern: bool,
    pub match_case: bool,
    pub whole_words: bool,
}

/// A query that is ready to look with.
#[derive(Clone)]
pub(crate) struct Matcher {
    regex: Regex,
    /// Whether one match can go over the end of a line.
    crosses: bool,
    pattern: bool,
}

impl Matcher {
    /// Nothing for an empty query, and an error for a pattern that isn't one.
    pub(crate) fn new(query: &Query) -> Result<Option<Self>, ()> {
        if query.text.is_empty() {
            return Ok(None);
        }
        let mut source = if query.pattern {
            format!("(?:{})", query.text)
        } else {
            regex::escape(&query.text)
        };
        if query.whole_words {
            source = format!(r"\b{{start-half}}{source}\b{{end-half}}");
        }
        let regex = RegexBuilder::new(&source)
            .case_insensitive(!query.match_case)
            .multi_line(true)
            .build()
            .map_err(drop)?;
        let meaning = regex_syntax::ParserBuilder::new()
            .multi_line(true)
            .build()
            .parse(&source)
            .map_err(drop)?;
        Ok(Some(Self {
            regex,
            crosses: crosses(&meaning),
            pattern: query.pattern,
        }))
    }

    /// Calls with each match in a range of lines until told to stop.
    pub(crate) fn each(
        &self,
        text: &Text,
        range: Range<usize>,
        mut found: impl FnMut(Range<usize>) -> bool,
    ) {
        for (start, block) in self.blocks(text, range) {
            for hit in self.regex.find_iter(&block) {
                if !hit.is_empty() && !found(start + hit.start()..start + hit.end()) {
                    return;
                }
            }
        }
    }

    pub(crate) fn crosses(&self) -> bool {
        self.crosses
    }

    /// The text in pieces that no match goes over the end of.
    pub(crate) fn blocks(
        &self,
        text: &Text,
        range: Range<usize>,
    ) -> impl Iterator<Item = (usize, String)> {
        let (mut at, end, whole) = (range.start, range.end, self.crosses);
        std::iter::from_fn(move || {
            if at >= end {
                return None;
            }
            let stop = if whole || end - at <= BLOCK {
                end
            } else {
                text.line_end(text.line_at(at + BLOCK)).min(end)
            };
            let block = (at, text.slice(at..stop));
            at = stop;
            Some(block)
        })
    }

    /// What takes the place of each match in a range of lines. In a pattern `$1` is its first group.
    pub(crate) fn replacements(
        &self,
        text: &Text,
        range: Range<usize>,
        with: &str,
    ) -> Vec<(Range<usize>, String)> {
        let mut all = Vec::new();
        for (start, block) in self.blocks(text, range) {
            if !self.pattern {
                all.extend(
                    self.regex
                        .find_iter(&block)
                        .map(|hit| (start + hit.start()..start + hit.end(), with.to_owned())),
                );
                continue;
            }
            for groups in self.regex.captures_iter(&block) {
                let hit = groups.get_match();
                if !hit.is_empty() {
                    let mut text = String::new();
                    groups.expand(with, &mut text);
                    all.push((start + hit.start()..start + hit.end(), text));
                }
            }
        }
        all
    }
}

fn crosses(meaning: &Hir) -> bool {
    match meaning.kind() {
        HirKind::Literal(literal) => literal.0.contains(&b'\n'),
        HirKind::Class(Class::Unicode(class)) => class
            .iter()
            .any(|range| range.start() <= '\n' && '\n' <= range.end()),
        HirKind::Class(Class::Bytes(class)) => class
            .iter()
            .any(|range| range.start() <= b'\n' && b'\n' <= range.end()),
        HirKind::Repetition(repetition) => crosses(&repetition.sub),
        HirKind::Capture(capture) => crosses(&capture.sub),
        HirKind::Concat(parts) | HirKind::Alternation(parts) => parts.iter().any(crosses),
        HirKind::Empty | HirKind::Look(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matcher(text: &str, pattern: bool) -> Matcher {
        Matcher::new(&Query {
            text: text.into(),
            pattern,
            ..Query::default()
        })
        .unwrap()
        .unwrap()
    }

    #[test]
    fn only_some_patterns_go_over_lines() {
        for (pattern, over) in [
            (r"a.b", false),
            (r"\w+$", false),
            (r"a\s", true),
            (r"[^a]", true),
            (r"(?s)a.b", true),
            ("a\nb", true),
        ] {
            assert_eq!(matcher(pattern, true).crosses(), over, "{pattern}");
        }
    }

    #[test]
    fn a_long_text_is_searched_to_its_end() {
        let text = Text::from("one two\n".repeat(20_000).as_str());
        let mut found = Vec::new();
        matcher("TWO", false).each(&text, 0..text.len(), |hit| {
            found.push(hit);
            true
        });
        assert_eq!(found.len(), 20_000);
        assert!(found.iter().all(|hit| text.slice(hit.clone()) == "two"));
    }
}
