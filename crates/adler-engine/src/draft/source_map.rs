use std::fs;
use std::path::Path;

use serde::Deserialize;

use super::NAME;

/// Says where in someone's files each part of a bundled script comes from.
pub struct SourceMap {
    files: Vec<String>,
    lines: Vec<Vec<Piece>>,
}

/// From `column` on, a line of the script comes from this place.
struct Piece {
    column: i64,
    file: usize,
    from_line: i64,
    from_column: i64,
}

#[derive(Deserialize)]
struct Written {
    sources: Vec<String>,
    mappings: String,
}

impl SourceMap {
    /// Reads a source map, whose files have full paths. The ones in the folder the program runs in
    /// are named from there.
    pub fn read(path: &Path) -> Option<Self> {
        let written: Written = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        let here = std::env::current_dir().unwrap_or_default();
        let files = written
            .sources
            .iter()
            .map(|source| {
                let source = Path::new(source);
                let short = source.strip_prefix(&here).unwrap_or(source);
                short.to_string_lossy().into_owned()
            })
            .collect();
        Some(Self {
            files,
            lines: pieces(&written.mappings),
        })
    }

    /// Replaces every place in the script that a text mentions, such as a stack trace, with the one
    /// it comes from.
    pub fn locate(&self, text: &str) -> String {
        let mut located = String::with_capacity(text.len());
        let mut left = text;
        while let Some(at) = left.find(NAME) {
            let (before, found) = left.split_at(at);
            located.push_str(before);
            let after = &found[NAME.len()..];
            let length = after
                .find(|letter: char| !letter.is_ascii_digit() && letter != ':')
                .unwrap_or(after.len());
            let (place, rest) = after.split_at(length);
            let origin = place
                .strip_prefix(':')
                .and_then(|place| place.split_once(':'))
                .and_then(|(line, column)| self.origin(line.parse().ok()?, column.parse().ok()?));
            match origin {
                Some(origin) => located.push_str(&origin),
                None => located.push_str(&found[..NAME.len() + length]),
            }
            left = rest;
        }
        located.push_str(left);
        located
    }

    fn origin(&self, line: usize, column: i64) -> Option<String> {
        let pieces = self.lines.get(line.checked_sub(1)?)?;
        let after = pieces.partition_point(|piece| piece.column < column);
        let piece = pieces.get(after.checked_sub(1)?)?;
        Some(format!(
            "{}:{}:{}",
            self.files.get(piece.file)?,
            piece.from_line + 1,
            piece.from_column + 1
        ))
    }
}

fn pieces(mappings: &str) -> Vec<Vec<Piece>> {
    let (mut file, mut from_line, mut from_column) = (0, 0, 0);
    mappings
        .split(';')
        .map(|line| {
            let mut column = 0;
            line.split(',')
                .filter_map(|piece| {
                    let mut numbers = numbers(piece);
                    column += numbers.next()?;
                    file += numbers.next()?;
                    from_line += numbers.next()?;
                    from_column += numbers.next()?;
                    Some(Piece {
                        column,
                        file: usize::try_from(file).ok()?,
                        from_line,
                        from_column,
                    })
                })
                .collect()
        })
        .collect()
}

/// Reads numbers written in base 64, five bits at a time with the lowest first.
fn numbers(written: &str) -> impl Iterator<Item = i64> + '_ {
    let mut digits = written.bytes().filter_map(|digit| {
        Some(i64::from(match digit {
            b'A'..=b'Z' => digit - b'A',
            b'a'..=b'z' => digit - b'a' + 26,
            b'0'..=b'9' => digit - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        }))
    });
    std::iter::from_fn(move || {
        let (mut value, mut shift) = (0, 0);
        loop {
            let digit = digits.next()?;
            value |= (digit & 31) << shift;
            if digit & 32 == 0 {
                break;
            }
            shift += 5;
        }
        Some(if value & 1 == 0 {
            value >> 1
        } else {
            -(value >> 1)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_lead_back_to_the_files() {
        let map = SourceMap {
            files: vec!["app/main.tsx".into(), "app/field.tsx".into()],
            lines: pieces("AAAA;;AACA,IAAI,QCCJ;ACAA"),
        };
        let stack = "Error: no\n    at draw (adler:interface:3:6)\n    at adler:interface:3:13\n    at adler:interface:2:1";
        assert_eq!(
            map.locate(stack),
            "Error: no\n    at draw (app/main.tsx:2:5)\n    at app/field.tsx:3:1\n    at adler:interface:2:1"
        );
    }
}
