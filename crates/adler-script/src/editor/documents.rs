use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use adler_edit::{Bell, Document, DocumentState};

/// What a script asked for under a number.
type Suggestions = (u32, Vec<String>);

/// A document whose state the script follows.
struct Followed {
    document: Document,
    touched: u64,
    told: Option<DocumentState>,
}

/// The documents that a script made or follows.
pub(crate) struct Documents {
    own: HashMap<u32, Document>,
    followed: HashMap<u32, Followed>,
    bell: Bell,
    suggest: Sender<Suggestions>,
    suggested: Receiver<Suggestions>,
}

impl Documents {
    pub(crate) fn new(ring: impl Fn() + Send + Sync + 'static) -> Self {
        let (suggest, suggested) = channel();
        Self {
            own: HashMap::new(),
            followed: HashMap::new(),
            bell: Arc::new(ring),
            suggest,
            suggested,
        }
    }

    /// Wakes the window when a document changes on another thread.
    pub(super) fn listen_to(&self, document: &Document) {
        document.ring(&self.bell);
    }

    /// Makes a document that stays open until the script closes it.
    pub(super) fn open(&mut self, text: &str) -> u32 {
        let document = Document::new(text);
        let number = document.number();
        self.own.insert(number, document);
        number
    }

    pub(super) fn close(&mut self, number: u32) {
        self.own.remove(&number);
    }

    pub(super) fn follow(&mut self, document: Document) {
        self.listen_to(&document);
        self.followed.insert(
            document.number(),
            Followed {
                document,
                touched: 0,
                told: None,
            },
        );
    }

    pub(super) fn leave(&mut self, number: u32) {
        self.followed.remove(&number);
    }

    /// Looks for words like this one on another thread, since that takes a while.
    pub(super) fn suggest(&self, document: Document, ask: u32, word: String) {
        let (suggest, ring) = (self.suggest.clone(), self.bell.clone());
        std::thread::spawn(move || {
            let _ = suggest.send((ask, document.suggestions(&word)));
            ring();
        });
    }

    /// The states that are others than before, and the suggestions that came.
    pub(super) fn news(&mut self) -> (Vec<(u32, String)>, Vec<Suggestions>) {
        let mut states = Vec::new();
        for (&number, followed) in &mut self.followed {
            let touched = followed.document.touched();
            if touched == followed.touched {
                continue;
            }
            followed.touched = touched;
            let state = followed.document.state();
            if followed.told.as_ref() != Some(&state) {
                states.push((
                    number,
                    serde_json::to_string(&state).expect("plain numbers"),
                ));
                followed.told = Some(state);
            }
        }
        (states, self.suggested.try_iter().collect())
    }
}
