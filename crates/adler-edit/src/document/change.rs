use std::ops::Range;

use crop::{Rope, RopeBuilder};

use super::text::Text;

/// From this many edits at once the text is put together anew, which is then faster.
const MANY: usize = 512;
/// With more edits than this, everything from the first to the last counts as one change.
const TOLD_APART: usize = 64;

/// Text that takes the place of what was in a range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
}

impl Edit {
    pub fn new(range: Range<usize>, text: impl Into<String>) -> Self {
        Self {
            range,
            text: text.into(),
        }
    }

    fn is_nothing(&self) -> bool {
        self.range.is_empty() && self.text.is_empty()
    }
}

/// Lines that took the place of others. The line it starts in is one of them on both sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Splice {
    pub line: usize,
    /// How many lines after the first one there were.
    pub removed: usize,
    /// How many lines after the first one there are now.
    pub added: usize,
    /// How far into the first line it starts, and how much text was there and is there now.
    pub column: usize,
    pub before: usize,
    pub after: usize,
}

/// Edits in order that don't touch each other, and lie within the text.
pub(super) fn in_order(text: &Text, mut edits: Vec<Edit>) -> Vec<Edit> {
    edits.sort_by_key(|edit| (edit.range.start, edit.range.end));
    let mut end = 0;
    edits.retain_mut(|edit| {
        let start = text.floor(edit.range.start);
        edit.range = start..text.floor(edit.range.end.max(start));
        let apart = start >= end && !edit.is_nothing();
        if apart {
            end = edit.range.end;
        }
        apart
    });
    edits
}

/// Makes edits that are in order. Returns what undoes them, and which lines changed, last first.
pub(super) fn make(text: &mut Text, edits: &[Edit]) -> (Vec<Edit>, Vec<Splice>) {
    let mut undoing = Vec::with_capacity(edits.len());
    let (mut added, mut removed) = (0, 0);
    for edit in edits {
        let start = edit.range.start + added - removed;
        undoing.push(Edit {
            range: start..start + edit.text.len(),
            text: text.slice(edit.range.clone()),
        });
        added += edit.text.len();
        removed += edit.range.len();
    }
    let breaks = |text: &str| text.bytes().filter(|&byte| byte == b'\n').count();
    let splices = if edits.len() <= TOLD_APART {
        edits
            .iter()
            .zip(&undoing)
            .rev()
            .map(|(edit, undo)| {
                let line = text.line_at(edit.range.start);
                Splice {
                    line,
                    removed: breaks(&undo.text),
                    added: breaks(&edit.text),
                    column: edit.range.start - text.line_start(line),
                    before: undo.text.len(),
                    after: edit.text.len(),
                }
            })
            .collect()
    } else {
        let (start, end) = (edits[0].range.start, edits[edits.len() - 1].range.end);
        let (line, last) = (text.line_at(start), text.line_at(end));
        let more: usize = edits.iter().map(|edit| breaks(&edit.text)).sum();
        let fewer: usize = undoing.iter().map(|edit| breaks(&edit.text)).sum();
        vec![Splice {
            line,
            removed: last - line,
            added: last - line + more - fewer,
            column: start - text.line_start(line),
            before: end - start,
            after: end - start + added - removed,
        }]
    };
    if edits.len() < MANY {
        for edit in edits.iter().rev() {
            text.0.replace(edit.range.clone(), &edit.text);
        }
    } else {
        text.0 = rebuilt(text, edits);
    }
    (undoing, splices)
}

fn rebuilt(text: &Text, edits: &[Edit]) -> Rope {
    let mut builder = RopeBuilder::new();
    let mut at = 0;
    for edit in edits {
        for piece in text.pieces(at..edit.range.start) {
            builder.append(piece);
        }
        builder.append(&edit.text);
        at = edit.range.end;
    }
    for piece in text.pieces(at..text.len()) {
        builder.append(piece);
    }
    builder.build()
}

/// Where places in the text went when it was edited.
pub(crate) struct Moves(Vec<(Range<usize>, Range<usize>)>);

impl Moves {
    pub(super) fn new(edits: &[Edit], undoing: &[Edit]) -> Self {
        Self(
            edits
                .iter()
                .zip(undoing)
                .map(|(edit, undo)| (edit.range.clone(), undo.range.clone()))
                .collect(),
        )
    }

    fn of(&self, at: usize, behind: bool) -> usize {
        let past = self.0.partition_point(|(old, _)| {
            if behind {
                old.start <= at
            } else {
                old.start < at
            }
        });
        let Some((old, new)) = past.checked_sub(1).map(|last| &self.0[last]) else {
            return at;
        };
        if at >= old.end && (behind || old.end > old.start || at > old.end) {
            new.end + (at - old.end)
        } else if behind {
            new.end
        } else {
            new.start
        }
    }

    /// Where a place went. Text that came right there is behind it.
    pub(crate) fn before(&self, at: usize) -> usize {
        self.of(at, false)
    }

    /// Where a place went. Text that came right there is in front of it.
    pub(crate) fn after(&self, at: usize) -> usize {
        self.of(at, true)
    }

    /// Whether an edit reached into the inside of a range.
    pub(crate) fn touch(&self, range: &Range<usize>) -> bool {
        let past = self.0.partition_point(|(old, _)| old.start < range.end);
        past.checked_sub(1).is_some_and(|last| {
            self.0[last].0.end > range.start || self.0[last].0.start > range.start
        })
    }
}
