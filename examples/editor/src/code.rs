use std::ops::Range;

use adler::edit::{Found, Highlighter, Text};

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "class", "const", "continue", "else", "enum", "export",
    "false", "fn", "for", "from", "function", "if", "impl", "import", "in", "let", "loop", "match",
    "mod", "move", "mut", "new", "null", "pub", "return", "self", "static", "struct", "trait",
    "true", "type", "use", "where", "while",
];

/// Colours what most languages with braces have in common, one line at a time.
pub struct Code;

impl Highlighter for Code {
    fn highlight(&mut self, text: &Text, range: Range<usize>, found: &mut Found) {
        let mut start = range.start;
        for line in text.slice(range).split('\n') {
            highlight_line(line, start, found);
            start += line.len() + 1;
        }
    }
}

fn highlight_line(line: &str, start: usize, found: &mut Found) {
    let mut at = 0;
    while let Some(first) = line[at..].chars().next() {
        let rest = &line[at..];
        let until = |ends: fn(char) -> bool| rest.find(ends).unwrap_or(rest.len());
        let (length, style) = match first {
            '/' if rest.starts_with("//") => (rest.len(), Some("comment")),
            '"' => (string(rest), Some("string")),
            '0'..='9' => (until(|next| !next.is_alphanumeric()), Some("number")),
            _ if first.is_alphabetic() || first == '_' => {
                let length = until(|next| !next.is_alphanumeric() && next != '_');
                let word = &rest[..length];
                let style = if KEYWORDS.contains(&word) {
                    Some("keyword")
                } else if rest[length..].starts_with('(') {
                    Some("call")
                } else if first.is_uppercase() {
                    Some("type")
                } else {
                    None
                };
                (length, style)
            }
            _ => (first.len_utf8(), None),
        };
        if let Some(style) = style {
            found.add(start + at..start + at + length, style);
        }
        at += length;
    }
}

/// How long a string is that starts here, which ends with the line if nothing closes it.
fn string(text: &str) -> usize {
    let mut escaped = false;
    for (at, next) in text.char_indices().skip(1) {
        match next {
            '"' if !escaped => return at + 1,
            _ => escaped = next == '\\' && !escaped,
        }
    }
    text.len()
}
