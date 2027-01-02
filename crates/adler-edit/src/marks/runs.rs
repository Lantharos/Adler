use std::ops::Range;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use super::Marks;
use crate::document::{Document, Edit, Moves, Text, WeakDocument};

/// Finds what to colour in a document. It works on a thread of its own, and only on what is asked for,
/// so it may take its time.
pub trait Highlighter: Send + 'static {
    /// The document has another text than before, such as when it was just opened.
    fn opened(&mut self, _text: &Text) {}

    /// The document was edited. The edits say what of the text before they replaced.
    fn edited(&mut self, _before: &Text, _after: &Text, _edits: &[Edit]) {}

    /// Finds what to colour in a range, which starts and ends with lines unless they are very long.
    fn highlight(&mut self, text: &Text, range: Range<usize>, found: &mut Found);
}

/// What a [`Highlighter`] found to colour.
#[derive(Default)]
pub struct Found {
    runs: Vec<(Range<usize>, u16)>,
    names: Vec<&'static str>,
}

impl Found {
    /// Gives a range of the text a style, by the name it has in the interface.
    pub fn add(&mut self, range: Range<usize>, style: &'static str) {
        let known = self.names.iter().position(|name| *name == style);
        let style = known.unwrap_or_else(|| {
            self.names.push(style);
            self.names.len() - 1
        });
        self.runs.push((range, style as u16));
    }
}

enum Order {
    Open(u64, Text),
    Edit(u64, Text, Arc<[Edit]>),
    Look(Range<usize>),
}

/// The coloured runs around what is on screen, and who finds them.
#[derive(Default)]
pub(crate) struct Runs {
    marks: Marks<u16>,
    names: Vec<&'static str>,
    orders: Option<Sender<Order>>,
}

impl Runs {
    pub(crate) fn start(
        &mut self,
        document: WeakDocument,
        (revision, text): (u64, Text),
        highlighter: Box<dyn Highlighter>,
    ) {
        let (orders, receive) = channel();
        self.marks.restart(revision);
        std::thread::Builder::new()
            .name("highlighter".into())
            .spawn(move || work(document, revision, text, highlighter, receive))
            .expect("a thread can start");
        self.orders = Some(orders);
    }

    pub(crate) fn stop(&mut self, revision: u64) {
        self.orders = None;
        self.marks.restart(revision);
    }

    pub(crate) fn restart(&mut self, revision: u64, text: &Text) {
        self.marks.restart(revision);
        self.order(|| Order::Open(revision, text.clone()));
    }

    pub(crate) fn follow(
        &mut self,
        revision: u64,
        text: &Text,
        edits: &[Edit],
        moves: &Arc<Moves>,
    ) {
        if self.orders.is_none() {
            return;
        }
        self.marks.follow(revision, moves);
        self.order(|| Order::Edit(revision, text.clone(), edits.into()));
        let wanted = self.marks.wanted.clone();
        self.order(|| Order::Look(wanted));
    }

    pub(crate) fn want(&mut self, shown: &Range<usize>, most: usize) {
        if self.orders.is_some()
            && let Some(range) = self.marks.want(shown, most)
        {
            self.order(|| Order::Look(range));
        }
    }

    fn order(&self, order: impl FnOnce() -> Order) {
        if let Some(orders) = &self.orders {
            let _ = orders.send(order());
        }
    }

    pub(crate) fn version(&self) -> u64 {
        self.marks.version
    }

    pub(crate) fn names(&self) -> &[&'static str] {
        &self.names
    }

    pub(crate) fn within(&self, range: Range<usize>) -> impl Iterator<Item = &(Range<usize>, u16)> {
        self.marks.within(range)
    }
}

/// Does what it is told until the document is gone or has another highlighter. Of several ranges to
/// look at, only the last one still matters.
fn work(
    document: WeakDocument,
    mut revision: u64,
    mut text: Text,
    mut highlighter: Box<dyn Highlighter>,
    orders: Receiver<Order>,
) {
    highlighter.opened(&text);
    let mut names = Vec::new();
    while let Ok(order) = orders.recv() {
        let mut look = None;
        for order in std::iter::once(order).chain(orders.try_iter()) {
            match order {
                Order::Open(now, opened) => {
                    (revision, text) = (now, opened);
                    highlighter.opened(&text);
                    look = None;
                }
                Order::Edit(now, after, edits) => {
                    highlighter.edited(&text, &after, &edits);
                    (revision, text) = (now, after);
                }
                Order::Look(range) => look = Some(range),
            }
        }
        let Some(range) = look else {
            continue;
        };
        let range = whole_lines(&text, range);
        let mut found = Found {
            runs: Vec::new(),
            names: std::mem::take(&mut names),
        };
        highlighter.highlight(&text, range.clone(), &mut found);
        let Found {
            mut runs,
            names: known,
        } = found;
        runs.sort_by_key(|(range, _)| range.start);
        names.clone_from(&known);
        let Some(document) = document.upgrade() else {
            return;
        };
        document.act(|inner| {
            inner.runs.marks.take(revision, range, runs);
            inner.runs.names = known;
            inner.touch();
        });
    }
}

/// Up to this far from a range its lines are taken whole.
const LONGEST_LINE: usize = 16 * 1024;

fn whole_lines(text: &Text, range: Range<usize>) -> Range<usize> {
    let end = range.end.min(text.len());
    let start = text.line_start(text.line_at(range.start.min(end)));
    let last = text.line_end(text.line_at(end));
    let near = |line: usize, at: usize| at.abs_diff(line) <= LONGEST_LINE;
    let from = if near(start, range.start) {
        start
    } else {
        text.floor(range.start)
    };
    from..if near(last, end) {
        last
    } else {
        text.floor(end)
    }
}

impl Document {
    /// Colours the document with what a highlighter finds, for as long as it is open.
    pub fn highlight_with(&self, highlighter: impl Highlighter) {
        let document = self.downgrade();
        self.act(|inner| {
            let now = (inner.revision, inner.text.clone());
            inner.runs.start(document, now, Box::new(highlighter));
            inner.touch();
        });
    }

    /// Shows the text in one colour again.
    pub fn stop_highlighting(&self) {
        self.act(|inner| {
            inner.runs.stop(inner.revision);
            inner.touch();
        });
    }
}
