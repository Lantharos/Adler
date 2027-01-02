use adler_scene::{MOST_READ, Read, ReadPlace, ReadRun};

use super::View;
use super::layout::line::SwapKind;
use super::paint::scenery::Block;
use crate::document::{Caret, Carets, Inner, Text};
use crate::writing::is_word;

/// A character that takes more bytes than this is read in pieces.
const LONGEST: usize = 200;

/// A run with where its characters are in the document.
struct Run {
    read: ReadRun,
    starts: Vec<usize>,
    end: usize,
}

impl Run {
    fn push(&mut self, at: usize, text: &str, place: [f32; 2]) {
        self.starts.push(at);
        self.read.text.push_str(text);
        self.read.lengths.push(text.len() as u8);
        self.read.places.push(place);
    }
}

/// What a field with this text tells a screen reader. Places in it count the units JavaScript counts
/// text in.
pub fn read_field(text: &str, caret: usize, anchor: usize) -> Read {
    let text = Text::from(text);
    let places = [anchor, caret].map(|at| text.at_units(at));
    let mut selection = places.map(|_| ReadPlace::default());
    let mut runs = vec![ReadRun::default()];
    let (mut at, mut in_word) = (0, false);
    loop {
        let run = runs.len() - 1;
        let here = &mut runs[run];
        for (place, found) in places.iter().zip(&mut selection) {
            if *place == at {
                *found = ReadPlace {
                    run,
                    character: here.lengths.len(),
                };
            }
        }
        if at == text.len() {
            break;
        }
        let next = text.after(at);
        let next = if next - at > LONGEST {
            text.floor(at + LONGEST)
        } else {
            next
        };
        let character = text.slice(at..next);
        let word = character.chars().next().is_some_and(is_word);
        if word && !in_word {
            here.words.push(here.lengths.len() as u8);
        }
        in_word = word;
        here.text.push_str(&character);
        here.lengths.push(character.len() as u8);
        here.goes_on = character != "\n" && here.lengths.len() == MOST_READ && next < text.len();
        if here.goes_on || character == "\n" {
            runs.push(ReadRun::default());
        }
        at = next;
    }
    Read {
        several_lines: runs.iter().any(|run| run.text.ends_with('\n')),
        selection: Some(selection),
        runs,
        read_only: false,
    }
}

/// How many units are in front of a place that a screen reader knows from [`read_field`].
pub fn field_units(text: &str, place: ReadPlace) -> usize {
    let runs = read_field(text, 0, 0).runs;
    let before: usize = runs.iter().take(place.run).map(|run| run.text.len()).sum();
    let lengths = runs.get(place.run).map_or(&[][..], |run| &run.lengths);
    let inside: usize = lengths
        .iter()
        .take(place.character)
        .map(|&length| usize::from(length))
        .sum();
    Text::from(text).units(before + inside)
}

impl View {
    /// The rows of a block, in runs.
    fn read_block(&self, inner: &Inner, block: &Block, runs: &mut Vec<Run>) {
        let metrics = &self.metrics;
        let text = &inner.text;
        let line = self.lines.get(block.line);
        for part in block.parts.clone() {
            let here = &line.parts[part];
            let from = text.line_start(block.line) + here.range.start;
            let shown = self.shown(block.line, part);
            let left = self.text_left(block.line, part);
            for row in 0..here.rows {
                let mut places = shown.flow.characters(row);
                places.sort_by_key(|(range, _)| range.start);
                let mut places = places.into_iter().peekable();
                let range = shown.flow.range(row);
                let (mut at, end) = (
                    from + shown.swaps.to_own(range.start),
                    from + shown.swaps.to_own(range.end).min(here.range.len()),
                );
                let run = |at: usize| Run {
                    read: ReadRun {
                        rect: [
                            left,
                            block.top + row as f32 * metrics.row,
                            shown.flow.width(row) * metrics.scale,
                            metrics.row,
                        ]
                        .map(|side| side / metrics.scale),
                        right_to_left: shown.flow.reads_left(),
                        ..ReadRun::default()
                    },
                    starts: Vec::new(),
                    end: at,
                };
                runs.push(run(at));
                let mut in_word = false;
                while at < end {
                    if runs[runs.len() - 1].starts.len() == MOST_READ {
                        let last = runs.len() - 1;
                        runs[last].read.goes_on = true;
                        runs[last].end = at;
                        runs.push(run(at));
                    }
                    let run = runs.last_mut().expect("the row has a run");
                    let fold =
                        shown.swaps.0.iter().find(|swap| {
                            swap.kind == SwapKind::Fold && from + swap.own.start == at
                        });
                    let (next, read) = match fold {
                        Some(fold) => (from + fold.own.end, "⋯".to_owned()),
                        None => {
                            let next = text.after(at).min(end);
                            let whole = text.slice(at..next);
                            match whole.chars().next() {
                                Some(first) if whole.len() > LONGEST => {
                                    (at + first.len_utf8(), first.to_string())
                                }
                                _ => (next, whole),
                            }
                        }
                    };
                    let past = shown.swaps.to_shown(next - from);
                    let mut place: Option<[f32; 2]> = None;
                    while let Some((_, [x, width])) =
                        places.next_if(|(range, _)| range.start < past)
                    {
                        let [left, wide] = place.unwrap_or([x, 0.0]);
                        place = Some([left.min(x), wide + width]);
                    }
                    let word = read.chars().next().is_some_and(is_word);
                    if word && !in_word {
                        run.read.words.push(run.starts.len() as u8);
                    }
                    in_word = word;
                    run.push(at, &read, place.unwrap_or_default());
                    at = next;
                }
                let run = runs.last_mut().expect("the row has a run");
                run.end = end;
                let ends_line = part + 1 == line.parts.len() && row + 1 == here.rows;
                if ends_line && end < text.len() {
                    run.push(end, "\n", [shown.flow.width(row), 0.0]);
                    run.end = end + 1;
                }
            }
        }
    }

    fn runs(&self, inner: &Inner) -> Vec<Run> {
        let mut runs = Vec::new();
        for block in &self.scenery.blocks {
            self.read_block(inner, block, &mut runs);
        }
        runs
    }

    pub(super) fn read_out(&self) -> Read {
        let Some(document) = self.document.as_ref().filter(|_| !self.changed()) else {
            return Read::default();
        };
        document.quietly(|inner| {
            let runs = self.runs(inner);
            let find = |at: usize| {
                let run = runs
                    .iter()
                    .position(|run| at < run.end)
                    .unwrap_or(runs.len().saturating_sub(1));
                let starts = &runs.get(run)?.starts;
                Some(ReadPlace {
                    run,
                    character: starts.partition_point(|&start| start < at),
                })
            };
            let main = inner.carets.main();
            let selection = find(main.anchor).zip(find(main.head));
            Read {
                selection: selection.map(|(anchor, head)| [anchor, head]),
                several_lines: true,
                read_only: inner.manners.read_only,
                runs: runs.into_iter().map(|run| run.read).collect(),
            }
        })
    }

    /// Selects what a screen reader asked for, by the places it was told.
    pub fn select_read(&mut self, places: [ReadPlace; 2]) {
        let Some(document) = self.document.clone().filter(|_| !self.changed()) else {
            return;
        };
        document.quietly(|inner| {
            let runs = self.runs(inner);
            let [anchor, head] = places.map(|ReadPlace { run, character }| {
                let run = runs.get(run)?;
                Some(run.starts.get(character).copied().unwrap_or(run.end))
            });
            if let (Some(anchor), Some(head)) = (anchor, head) {
                inner.place(Carets::one(Caret::new(anchor, head)));
            }
        });
    }
}
