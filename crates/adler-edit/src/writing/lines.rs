use std::ops::Range;

use super::typing::Change;
use crate::document::{Caret, Carets, Edit, Inner, Kind};

impl Inner {
    pub(super) fn toggle_comment(&mut self) {
        let Some(comment) = self.manners.comment.clone() else {
            return;
        };
        let text = &self.text;
        let lines: Vec<(usize, String)> = self
            .touched_lines()
            .into_iter()
            .filter(|&line| !text.is_blank(line))
            .map(|line| (text.line_start(line), text.indent(line)))
            .collect();
        let commented = |(start, indent): &(usize, String)| {
            let at = start + indent.len();
            let end = text.floor(at + comment.len());
            text.slice(at..end) == comment
        };
        let edits = if !lines.is_empty() && lines.iter().all(commented) {
            lines
                .iter()
                .map(|(start, indent)| {
                    let at = start + indent.len();
                    let space = text.char_after(at + comment.len()) == Some(' ');
                    Edit::new(at..at + comment.len() + usize::from(space), "")
                })
                .collect()
        } else {
            let least = lines
                .iter()
                .map(|(_, indent)| indent.len())
                .min()
                .unwrap_or(0);
            lines
                .iter()
                .map(|(start, _)| Edit::new(start + least..start + least, format!("{comment} ")))
                .collect()
        };
        self.edit(Kind::Replace, edits, None);
    }

    /// The lines with carets, as ranges of neighbouring ones.
    fn blocks(&self) -> Vec<Range<usize>> {
        self.touched_lines()
            .chunk_by(|line, next| line + 1 == *next)
            .map(|block| block[0]..block[block.len() - 1] + 1)
            .collect()
    }

    pub(super) fn move_lines(&mut self, down: bool) {
        let (text, blocks) = (&self.text, self.blocks());
        let at_edge = |block: &Range<usize>| {
            if down {
                block.end == text.lines()
            } else {
                block.start == 0
            }
        };
        if blocks.iter().any(at_edge) {
            return;
        }
        let mut edits = Vec::new();
        let mut shifts: Vec<(Range<usize>, isize)> = Vec::new();
        for block in &blocks {
            let moved = text.line_start(block.start)..text.line_end(block.end - 1);
            let (taken, put, other) = if down {
                let other = text.line(block.end);
                (moved.end..text.line_end(block.end), moved.start, other)
            } else {
                let other = text.line(block.start - 1);
                (
                    text.line_start(block.start - 1)..moved.start,
                    moved.end,
                    other,
                )
            };
            let by = other.len() as isize + 1;
            shifts.push((moved, if down { by } else { -by }));
            let put_text = if down {
                format!("{other}\n")
            } else {
                format!("\n{other}")
            };
            edits.extend([Edit::new(taken, ""), Edit::new(put..put, put_text)]);
        }
        let carets = self.carets.map(|caret| {
            let shift = shifts
                .iter()
                .find(|(range, _)| range.start <= caret.start() && caret.start() <= range.end)
                .map_or(0, |(_, by)| *by);
            Caret::new(
                caret.anchor.saturating_add_signed(shift),
                caret.head.saturating_add_signed(shift),
            )
        });
        self.edit(Kind::Replace, edits, Some(carets));
    }

    pub(super) fn copy_lines(&mut self, down: bool) {
        let text = &self.text;
        let mut edits = Vec::new();
        for block in self.blocks() {
            let range = text.line_start(block.start)..text.line_end(block.end - 1);
            let copy = text.slice(range.clone());
            edits.push(if down {
                Edit::new(range.start..range.start, format!("{copy}\n"))
            } else {
                Edit::new(range.end..range.end, format!("\n{copy}"))
            });
        }
        let carets = (!down).then(|| {
            let mut before = 0;
            let blocks = self.blocks();
            let mut passed = blocks.iter().peekable();
            self.carets.map(|caret| {
                let line = text.line_at(caret.start());
                while let Some(block) = passed.next_if(|block| block.end <= line) {
                    before += text.line_end(block.end - 1) - text.line_start(block.start) + 1;
                }
                Caret::new(caret.anchor + before, caret.head + before)
            })
        });
        self.edit(Kind::Replace, edits, carets);
    }

    pub(super) fn delete_lines(&mut self) {
        let text = &self.text;
        let edits: Vec<Edit> = self
            .blocks()
            .into_iter()
            .map(|block| {
                let (start, end) = (text.line_start(block.start), text.line_past(block.end - 1));
                let last = block.end == text.lines();
                Edit::new(start - usize::from(last && start > 0)..end, "")
            })
            .collect();
        let mut removed = 0;
        let carets = edits
            .iter()
            .map(|edit| {
                let at = edit.range.start - removed;
                removed += edit.range.len();
                Caret::at(at)
            })
            .collect();
        self.edit(Kind::Replace, edits, Some(Carets::new(carets, 0)));
    }

    pub(super) fn blank_line(&mut self, below: bool) {
        self.change(Kind::Replace, |text, caret| {
            let line = text.line_at(caret.head);
            let indent = text.indent(line);
            if below {
                let end = text.line_end(line);
                Change::put(end..end, format!("\n{indent}"))
            } else {
                let start = text.line_start(line);
                Change {
                    range: start..start,
                    select: indent.len()..indent.len(),
                    text: format!("{indent}\n"),
                }
            }
        });
    }

    pub(super) fn trim_line_ends(&mut self) {
        let text = &self.text;
        let edits = (0..text.lines())
            .filter_map(|line| {
                let range = text.line_range(line);
                let spare: usize = text
                    .chars_before(range.end)
                    .take(range.len())
                    .take_while(|character| matches!(character, ' ' | '\t'))
                    .map(char::len_utf8)
                    .sum();
                (spare > 0).then(|| Edit::new(range.end - spare.min(range.len())..range.end, ""))
            })
            .collect();
        self.edit(Kind::Replace, edits, None);
    }
}
