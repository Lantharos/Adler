use super::carets::Carets;
use super::change::Edit;

/// How many steps can be undone.
const REMEMBERED: usize = 10_000;

/// What an edit did, by which edits after each other become one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Type,
    Erase,
    Replace,
}

struct Step {
    /// What undoes it, from the first change to the last.
    undoing: Vec<Vec<Edit>>,
    before: Carets,
    after: Carets,
}

/// Every edit that can be undone or done again, without the texts in between.
#[derive(Default)]
pub(super) struct History {
    past: Vec<Step>,
    future: Vec<Step>,
    /// How many steps were behind the text when it was saved.
    saved: Option<usize>,
    /// Whether that is still being written, so nothing is saved yet.
    writing: bool,
    forgotten: usize,
    last: Option<Kind>,
}

impl History {
    pub(super) fn new() -> Self {
        Self {
            saved: Some(0),
            ..Self::default()
        }
    }

    pub(super) fn add(&mut self, kind: Kind, undoing: Vec<Edit>, before: Carets, after: Carets) {
        let behind = self.behind();
        if !self.future.is_empty() {
            self.future.clear();
            self.saved.take_if(|saved| *saved > behind);
        }
        let joins = kind != Kind::Replace && self.last == Some(kind) && self.saved != Some(behind);
        self.last = Some(kind);
        if joins
            && let Some(step) = self.past.last_mut()
            && step.after == before
        {
            let changes = step.undoing.last_mut().expect("a step has changes");
            if let Err(undoing) = join(changes, undoing) {
                step.undoing.push(undoing);
            }
            step.after = after;
            return;
        }
        if self.past.len() == REMEMBERED {
            self.past.remove(0);
            self.forgotten += 1;
        }
        self.past.push(Step {
            undoing: vec![undoing],
            before,
            after,
        });
    }

    fn behind(&self) -> usize {
        self.forgotten + self.past.len()
    }

    /// Makes the next edit a step of its own.
    pub(super) fn part(&mut self) {
        self.last = None;
    }

    pub(super) fn save(&mut self) {
        self.saved = Some(self.behind());
        self.last = None;
    }

    /// Like [`save`](Self::save), for a text that is only now being written.
    pub(super) fn start_saving(&mut self) {
        self.writing = !self.is_saved();
        self.save();
    }

    /// Says how that went. Nobody knows what a failed one left behind, so nothing is saved then.
    pub(super) fn end_saving(&mut self, written: bool) {
        self.writing = false;
        self.saved.take_if(|_| !written);
    }

    pub(super) fn is_saved(&self) -> bool {
        !self.writing && self.saved == Some(self.behind())
    }

    pub(super) fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub(super) fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Goes one step back with what makes edits and returns what undoes those.
    pub(super) fn undo(&mut self, make: impl FnMut(&[Edit]) -> Vec<Edit>) -> Option<Carets> {
        let mut step = self.past.pop()?;
        step.turn(make);
        let carets = step.before.clone();
        self.future.push(step);
        self.last = None;
        Some(carets)
    }

    pub(super) fn redo(&mut self, make: impl FnMut(&[Edit]) -> Vec<Edit>) -> Option<Carets> {
        let mut step = self.future.pop()?;
        step.turn(make);
        let carets = step.after.clone();
        self.past.push(step);
        self.last = None;
        Some(carets)
    }
}

impl Step {
    fn turn(&mut self, mut make: impl FnMut(&[Edit]) -> Vec<Edit>) {
        self.undoing = std::mem::take(&mut self.undoing)
            .iter()
            .rev()
            .map(|edits| make(edits))
            .collect();
    }
}

/// Makes what undoes two edits after each other one edit at every caret, when they touch there.
fn join(first: &mut [Edit], next: Vec<Edit>) -> Result<(), Vec<Edit>> {
    if first.len() != next.len() {
        return Err(next);
    }
    let typed = |(index, (old, new)): (usize, (&Edit, &Edit))| {
        let before: usize = next[..index].iter().map(|edit| edit.range.len()).sum();
        new.text.is_empty() && old.range.end + before == new.range.start
    };
    let erased = |(index, (old, new)): (usize, (&Edit, &Edit))| {
        let before: usize = next[..index].iter().map(|edit| edit.text.len()).sum();
        let at = new.range.start + before;
        old.range.is_empty()
            && new.range.is_empty()
            && (at + new.text.len() == old.range.start || at == old.range.start)
    };
    let pairs = || first.iter().zip(&next).enumerate();
    if pairs().all(typed) {
        let mut before = 0;
        for (old, new) in first.iter_mut().zip(&next) {
            old.range = old.range.start + before..new.range.end;
            before += new.range.len();
        }
        return Ok(());
    }
    if !pairs().all(erased) {
        return Err(next);
    }
    let mut before = 0;
    for (old, new) in first.iter_mut().zip(next) {
        let forward = new.range.start + before == old.range.start;
        before += new.text.len();
        old.range = new.range;
        if forward {
            old.text.push_str(&new.text);
        } else {
            old.text.insert_str(0, &new.text);
        }
    }
    Ok(())
}
