use std::collections::HashMap;
use std::fmt;
use std::ops::Range;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Weak};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use specta::{Type, Types, datatype::DataType};
use tokio::sync::watch;

use super::carets::{Caret, Carets};
use super::change::Edit;
use super::history::Kind;
use super::inner::Inner;
use super::state::{DocumentState, Indent, Manners};
use super::text::Text;
use crate::writing::{Command, Selection};

static NEXT: AtomicU32 = AtomicU32::new(1);
static OPEN: LazyLock<Mutex<HashMap<u32, WeakDocument>>> = LazyLock::new(Mutex::default);

/// A text that people edit, with its carets and everything that can be undone.
///
/// It is a handle: clones are the same document, and work from every thread. The interface shows it
/// with `<textEditor>`, and gets it from a command or a topic like any other value. Once the last clone
/// is gone the document is closed, so keep one for as long as it is on screen.
#[derive(Clone)]
pub struct Document(Arc<Shared>);

pub(crate) struct WeakDocument(Weak<Shared>);

/// Wakes a window.
pub type Bell = Arc<dyn Fn() + Send + Sync>;

struct Shared {
    number: u32,
    inner: Mutex<Inner>,
    changed: watch::Sender<u64>,
    /// Held while the text is being written somewhere.
    saving: Mutex<()>,
    /// Wakes the windows that show it, for as long as there are those.
    bells: Mutex<Vec<Weak<dyn Fn() + Send + Sync>>>,
}

impl Drop for Shared {
    fn drop(&mut self) {
        OPEN.lock().unwrap().remove(&self.number);
    }
}

impl WeakDocument {
    pub(crate) fn upgrade(&self) -> Option<Document> {
        self.0.upgrade().map(Document)
    }
}

impl Document {
    pub fn new(text: &str) -> Self {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let inner = Inner::new(text);
        let document = Self(Arc::new(Shared {
            number,
            changed: watch::Sender::new(inner.touched),
            inner: Mutex::new(inner),
            saving: Mutex::default(),
            bells: Mutex::default(),
        }));
        OPEN.lock().unwrap().insert(number, document.downgrade());
        document
    }

    /// The number the interface knows it by.
    pub fn number(&self) -> u32 {
        self.0.number
    }

    /// The open document with a number.
    pub fn numbered(number: u32) -> Option<Self> {
        OPEN.lock().unwrap().get(&number)?.upgrade()
    }

    pub(crate) fn downgrade(&self) -> WeakDocument {
        WeakDocument(Arc::downgrade(&self.0))
    }

    /// Does something with the document, and tells everyone if it then shows something else.
    pub(crate) fn act<T>(&self, act: impl FnOnce(&mut Inner) -> T) -> T {
        let (result, touched) = self.reach(act);
        if touched {
            for bell in &*self.0.bells.lock().unwrap() {
                if let Some(bell) = bell.upgrade() {
                    bell();
                }
            }
        }
        result
    }

    /// Like [`act`](Self::act), for the window that shows it, which looks at it afterwards anyway.
    pub(crate) fn quietly<T>(&self, act: impl FnOnce(&mut Inner) -> T) -> T {
        self.reach(act).0
    }

    fn reach<T>(&self, act: impl FnOnce(&mut Inner) -> T) -> (T, bool) {
        let mut inner = self.0.inner.lock().unwrap();
        let before = inner.touched;
        let result = act(&mut inner);
        let errand = {
            let inner = &mut *inner;
            inner.search.resume(&inner.text)
        };
        let touched = inner.touched;
        drop(inner);
        if let Some(errand) = errand {
            errand.start(self.downgrade());
        }
        if touched != before {
            self.0.changed.send_replace(touched);
        }
        (result, touched != before)
    }

    /// Goes up with everything that happens to the document, like what [`watch`](Self::watch) gives.
    pub fn touched(&self) -> u64 {
        *self.0.changed.borrow()
    }

    /// Calls this whenever the document shows something else, from whichever thread changed it, until
    /// nobody keeps the bell any more.
    pub fn ring(&self, bell: &Bell) {
        let mut bells = self.0.bells.lock().unwrap();
        bells.retain(|bell| bell.strong_count() > 0);
        let bell = Arc::downgrade(bell);
        if !bells.iter().any(|known| known.ptr_eq(&bell)) {
            bells.push(bell);
        }
    }

    /// Changes with everything that happens to the document: edits, carets and what was found in it.
    pub fn watch(&self) -> watch::Receiver<u64> {
        self.0.changed.subscribe()
    }

    /// What an interface shows about it.
    pub fn state(&self) -> DocumentState {
        self.act(|inner| inner.state())
    }

    /// The text as it is now, to read from while the document goes on changing. Its lines all end with
    /// a line feed alone.
    pub fn snapshot(&self) -> Text {
        self.act(|inner| inner.text.clone())
    }

    /// The whole text, with its lines ending the way they did when it was opened.
    pub fn text(&self) -> String {
        let (text, returns) = self.act(|inner| (inner.text.clone(), inner.returns));
        written_out(&text, returns)
    }

    /// Whether its lines end with a carriage return and a line feed, as on Windows.
    pub fn ends_with_returns(&self) -> bool {
        self.act(|inner| inner.returns)
    }

    /// Changes how lines end in [`text`](Self::text).
    pub fn end_with_returns(&self, returns: bool) {
        self.act(|inner| {
            inner.returns = returns;
            inner.touch();
        });
    }

    /// Starts over with another text, as if the document had just been opened with it.
    pub fn open(&self, text: &str) {
        self.act(|inner| inner.open(text));
    }

    /// Makes this the text by changing only what is different between the first and the last
    /// difference, so carets, folds and the place on screen stay. It can be undone.
    pub fn set_text(&self, text: &str) {
        let text = text.replace("\r\n", "\n");
        self.act(|inner| {
            let same = |now: &mut dyn Iterator<Item = u8>, next: &mut dyn Iterator<Item = u8>| {
                now.zip(next).take_while(|(now, next)| now == next).count()
            };
            let rope = &inner.text.0;
            let most = rope.byte_len().min(text.len());
            let mut first = same(&mut rope.bytes(), &mut text.bytes());
            while !text.is_char_boundary(first) || !rope.is_char_boundary(first) {
                first -= 1;
            }
            let mut last = same(&mut rope.bytes().rev(), &mut text.bytes().rev()).min(most - first);
            while !text.is_char_boundary(text.len() - last) {
                last -= 1;
            }
            let edit = Edit::new(
                first..rope.byte_len() - last,
                &text[first..text.len() - last],
            );
            inner.edit(Kind::Replace, vec![edit], None);
        });
    }

    /// Edits the text in several places at once, as one step to undo. The ranges are all places in the
    /// text as it is, and an edit that reaches into an earlier one is left out.
    pub fn edit(&self, edits: impl IntoIterator<Item = Edit>) {
        self.act(|inner| inner.edit(Kind::Replace, edits.into_iter().collect(), None));
    }

    /// Puts text in the place of what is selected, at every caret.
    pub fn insert(&self, text: &str) {
        self.act(|inner| inner.insert(text));
    }

    /// What is selected, for the clipboard. In code with nothing selected that is the whole lines with
    /// carets in them.
    pub fn copy(&self) -> Option<String> {
        self.act(|inner| inner.copy())
    }

    /// Like [`copy`](Self::copy), and removes it.
    pub fn cut(&self) -> Option<String> {
        self.act(Inner::cut)
    }

    /// Puts in what was in the clipboard.
    pub fn paste(&self, text: &str) {
        self.act(|inner| inner.paste(text));
    }

    /// The carets and what is selected at them, in order.
    pub fn carets(&self) -> Vec<Caret> {
        self.act(|inner| inner.carets.all().to_vec())
    }

    /// The caret the view follows.
    pub fn main_caret(&self) -> Caret {
        self.act(|inner| inner.carets.main())
    }

    /// Puts carets where these are. The last one becomes the main one.
    pub fn set_carets(&self, carets: impl IntoIterator<Item = Caret>) {
        let carets: Vec<Caret> = carets.into_iter().collect();
        let main = carets.len().saturating_sub(1);
        self.act(|inner| inner.place(Carets::new(carets, main)));
    }

    /// Selects from one place to another, where the caret then is.
    pub fn select(&self, anchor: usize, head: usize) {
        self.set_carets([Caret::new(anchor, head)]);
    }

    /// Puts the caret in a line and column, which both count from one.
    pub fn go_to(&self, line: usize, column: usize) {
        self.act(|inner| {
            let text = &inner.text;
            let line = line.clamp(1, text.lines()) - 1;
            let end = text.line_end(line);
            let at = std::iter::successors(Some(text.line_start(line)), |&at| Some(text.after(at)))
                .take_while(|&at| at < end)
                .nth(column.saturating_sub(1))
                .unwrap_or(end);
            inner.place(Carets::one(Caret::at(at)));
        });
    }

    /// What is selected, with each selection on a line of its own.
    pub fn selected_text(&self) -> String {
        self.act(|inner| inner.selected_text())
    }

    /// What is selected now, to read later and on any thread.
    pub fn selection(&self) -> Selection {
        self.act(|inner| inner.selection())
    }

    pub fn undo(&self) {
        self.act(Inner::undo);
    }

    pub fn redo(&self) {
        self.act(Inner::redo);
    }

    /// Does what a key would.
    pub fn run(&self, command: Command) {
        self.act(|inner| inner.run(command));
    }

    /// Writes the whole text somewhere with this, and counts it as saved if that went well. What is
    /// typed in the meantime isn't saved yet.
    pub fn save<E>(&self, write: impl FnOnce(&str) -> Result<(), E>) -> Result<(), E> {
        let _one_at_a_time = self.0.saving.lock().unwrap();
        let (text, returns) = self.act(|inner| {
            inner.start_saving();
            (inner.text.clone(), inner.returns)
        });
        let result = write(&written_out(&text, returns));
        self.act(|inner| inner.end_saving(result.is_ok()));
        result
    }

    /// Says that what is there now was saved.
    pub fn mark_saved(&self) {
        self.act(Inner::save);
    }

    /// Whether it changed since it was opened or last marked as saved.
    pub fn is_changed(&self) -> bool {
        self.act(|inner| !inner.is_saved())
    }

    pub fn manners(&self) -> Manners {
        self.act(|inner| inner.manners.clone())
    }

    /// Changes how the document behaves while someone writes in it.
    pub fn set_manners(&self, manners: Manners) {
        self.act(|inner| {
            if inner.manners != manners {
                inner.manners = manners;
                inner.touch();
            }
        });
    }

    /// What the document is indented with, as far as its first lines tell.
    pub fn found_indent(&self) -> Option<Indent> {
        crate::writing::found_indent(&self.snapshot())
    }

    /// Folds a range of the text away. It should start at the end of a line.
    pub fn fold(&self, range: Range<usize>) {
        self.act(|inner| inner.fold(range));
    }

    /// The first line that is on screen.
    pub fn first_line(&self) -> usize {
        self.act(|inner| inner.first)
    }

    /// Shows the document from this line on.
    pub fn show_from(&self, line: usize) {
        self.act(|inner| {
            inner.first = line.min(inner.text.lines() - 1);
            inner.jump += 1;
            inner.touch();
        });
    }
}

impl PartialEq for Document {
    fn eq(&self, other: &Self) -> bool {
        self.number() == other.number()
    }
}

impl fmt::Debug for Document {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Document({})", self.number())
    }
}

fn written_out(text: &Text, returns: bool) -> String {
    let text = text.to_string();
    if returns {
        text.replace('\n', "\r\n")
    } else {
        text
    }
}

impl Serialize for Document {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u32(self.number())
    }
}

impl<'de> Deserialize<'de> for Document {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let number = u32::deserialize(deserializer)?;
        Self::numbered(number).ok_or_else(|| de::Error::custom("the document is closed"))
    }
}

impl Type for Document {
    fn definition(types: &mut Types) -> DataType {
        u32::definition(types)
    }
}
