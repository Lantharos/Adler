use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, LazyLock, Mutex};

use spellbook::Dictionary;

use super::Marks;
use crate::document::{Document, Moves, Text, WeakDocument};

/// Words longer than this aren't words.
const LONGEST_WORD: usize = 64;
const REMEMBERED_WORDS: usize = 20_000;
const SUGGESTED: usize = 8;

/// What is spelled wrong around what is on screen, and who checks it.
#[derive(Default)]
pub(crate) struct Spelling {
    marks: Marks<()>,
    checker: Option<(Arc<str>, Sender<(u64, Text, Range<usize>)>)>,
    /// Words the person taught it, which are right from then on.
    learned: Vec<String>,
}

impl Spelling {
    pub(crate) fn language(&self) -> Option<&str> {
        self.checker.as_ref().map(|(language, _)| &**language)
    }

    /// Checks in another language, or stops. Without a dictionary for it nothing is checked.
    pub(crate) fn speak(&mut self, document: WeakDocument, revision: u64, language: Option<&str>) {
        if self.language() == language {
            return;
        }
        self.marks.restart(revision);
        self.checker = language.map(|language| {
            let (ask, asked) = channel();
            let language: Arc<str> = language.into();
            let spoken = language.clone();
            std::thread::Builder::new()
                .name("spelling".into())
                .spawn(move || check(document, &spoken, asked))
                .expect("a thread can start");
            (language, ask)
        });
    }

    pub(crate) fn restart(&mut self, revision: u64) {
        self.marks.restart(revision);
    }

    pub(crate) fn follow(&mut self, revision: u64, text: &Text, moves: &Arc<Moves>) {
        if let Some((_, ask)) = &self.checker {
            self.marks.follow(revision, moves);
            let _ = ask.send((revision, text.clone(), self.marks.wanted.clone()));
        }
    }

    pub(crate) fn want(&mut self, shown: &Range<usize>, revision: u64, text: &Text) {
        if let Some((_, ask)) = &self.checker
            && let Some(range) = self.marks.want(shown, text.len())
        {
            let _ = ask.send((revision, text.clone(), range));
        }
    }

    pub(crate) fn version(&self) -> u64 {
        self.marks.version
    }

    pub(crate) fn within(&self, range: Range<usize>) -> impl Iterator<Item = Range<usize>> {
        self.marks.within(range).map(|(range, ())| range.clone())
    }
}

/// The dictionary of a language, which every document shares.
fn dictionary(language: &str) -> Option<Arc<Dictionary>> {
    type Read = HashMap<String, Option<Arc<Dictionary>>>;
    static READ: LazyLock<Mutex<Read>> = LazyLock::new(Mutex::default);
    let mut read = READ.lock().unwrap();
    if let Some(known) = read.get(language) {
        return known.clone();
    }
    let found = find(language).and_then(|path| {
        let aff = latin_or_utf8(std::fs::read(path.with_extension("aff")).ok()?);
        let dic = latin_or_utf8(std::fs::read(&path).ok()?);
        Dictionary::new(&aff, &dic).ok().map(Arc::new)
    });
    read.insert(language.to_owned(), found.clone());
    found
}

/// Older dictionaries are in an encoding with one byte for a character.
fn latin_or_utf8(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes)
        .unwrap_or_else(|error| error.as_bytes().iter().copied().map(char::from).collect())
}

/// Looks for `de-AT`, then for any other kind of German.
fn find(language: &str) -> Option<PathBuf> {
    let name = language.replace('-', "_");
    let short = name.split('_').next()?;
    let shared = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let folders = shared
        .split(':')
        .filter(|folder| !folder.is_empty())
        .chain(["/usr/share"])
        .flat_map(|folder| ["hunspell", "myspell"].map(|kind| Path::new(folder).join(kind)));
    let mut close = None;
    for folder in folders {
        let exact = folder.join(format!("{name}.dic"));
        if exact.exists() {
            return Some(exact);
        }
        let Ok(files) = std::fs::read_dir(folder) else {
            continue;
        };
        let mut others: Vec<PathBuf> = files
            .filter_map(|file| Some(file.ok()?.path()))
            .filter(|path| {
                path.extension().is_some_and(|kind| kind == "dic")
                    && path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .is_some_and(|stem| stem.split('_').next() == Some(short))
            })
            .collect();
        others.sort();
        close = close.or(others.into_iter().next());
    }
    close
}

fn check(document: WeakDocument, language: &str, asked: Receiver<(u64, Text, Range<usize>)>) {
    let Some(dictionary) = dictionary(language) else {
        return;
    };
    let mut known: HashMap<String, bool> = HashMap::new();
    while let Ok(first) = asked.recv() {
        let (revision, text, range) = asked.try_iter().last().unwrap_or(first);
        let range = whole_words(&text, range);
        let shown = text.slice(range.clone());
        if known.len() > REMEMBERED_WORDS {
            known.clear();
        }
        let wrong = words(&shown)
            .filter(|word| {
                let word = &shown[word.clone()];
                let right = known.get(word).copied().unwrap_or_else(|| {
                    let right = dictionary.check(word);
                    known.insert(word.to_owned(), right);
                    right
                });
                !right
            })
            .map(|word| (range.start + word.start..range.start + word.end, ()))
            .collect();
        let Some(document) = document.upgrade() else {
            return;
        };
        document.act(|inner| {
            let Spelling { marks, learned, .. } = &mut inner.spelling;
            marks.take(revision, range, wrong);
            let text = &inner.text;
            marks
                .items
                .retain(|(range, ())| !learned.contains(&text.slice(range.clone())));
            inner.touch();
        });
    }
}

fn whole_words(text: &Text, range: Range<usize>) -> Range<usize> {
    let end = text.floor(range.end);
    let start = text.floor(range.start).min(end);
    let inside = |character: &char| !character.is_whitespace();
    let before: usize = text
        .chars_before(start)
        .take(LONGEST_WORD)
        .take_while(inside)
        .map(char::len_utf8)
        .sum();
    let after: usize = text
        .chars_after(end)
        .take(LONGEST_WORD)
        .take_while(inside)
        .map(char::len_utf8)
        .sum();
    start - before..end + after
}

/// The words of a text that a dictionary may know. Names in code, with digits or capitals inside, and
/// addresses aren't any.
fn words(text: &str) -> impl Iterator<Item = Range<usize>> {
    let part = |character: char| {
        character.is_alphanumeric()
            || matches!(character, '\'' | '’' | '_' | '@' | '/' | '\\' | '.' | '-')
    };
    let mut at = 0;
    std::iter::from_fn(move || {
        let start = at + text[at..].find(part)?;
        let end = text[start..]
            .find(|character| !part(character))
            .map_or(text.len(), |length| start + length);
        at = end;
        Some((start, end))
    })
    .flat_map(move |(start, end)| {
        let chunk = &text[start..end];
        let trimmed = chunk.trim_matches(|character: char| !character.is_alphanumeric());
        let code = trimmed.contains(['_', '@', '/', '\\', '.'])
            || trimmed.contains(|character: char| character.is_numeric());
        let from = start + (trimmed.as_ptr() as usize - chunk.as_ptr() as usize);
        (!code && !trimmed.is_empty())
            .then(|| {
                trimmed.split('-').map(move |word| {
                    let start = from + (word.as_ptr() as usize - trimmed.as_ptr() as usize);
                    start..start + word.len()
                })
            })
            .into_iter()
            .flatten()
    })
    .filter(move |range| {
        let word = &text[range.clone()];
        let inner_capital = word.chars().skip(1).any(char::is_uppercase);
        (2..=LONGEST_WORD).contains(&word.len())
            && (!inner_capital || word.chars().all(char::is_uppercase))
    })
}

impl Document {
    /// Marks words that are spelled wrong in a language such as `en-GB`, or none. That needs a
    /// dictionary for it on the system.
    pub fn check_spelling(&self, language: Option<&str>) {
        let document = self.downgrade();
        self.act(|inner| {
            inner.spelling.speak(document, inner.revision, language);
            inner.touch();
        });
    }

    /// The word at a place that is spelled wrong, if it is.
    pub fn misspelled(&self, at: usize) -> Option<Range<usize>> {
        self.act(|inner| {
            inner
                .spelling
                .within(at.saturating_sub(1)..at + 1)
                .find(|range| range.start <= at && at <= range.end)
        })
    }

    /// What a word may have been meant to be. This can take a while, so it is nothing for the thread
    /// of a window.
    pub fn suggestions(&self, word: &str) -> Vec<String> {
        let language = self.act(|inner| inner.spelling.language().map(str::to_owned));
        let mut found = Vec::new();
        if let Some(dictionary) = language.and_then(|language| dictionary(&language)) {
            dictionary.suggest(word, &mut found);
        }
        found.truncate(SUGGESTED);
        found
    }

    /// Takes a word as right from now on, in this document.
    pub fn learn(&self, word: &str) {
        self.act(|inner| {
            inner.spelling.learned.push(word.to_owned());
            let text = &inner.text;
            inner
                .spelling
                .marks
                .items
                .retain(|(range, ())| text.slice(range.clone()) != word);
            inner.spelling.marks.version += 1;
            inner.touch();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::words;

    #[test]
    fn code_and_addresses_arent_words() {
        let text = "It’s a well-known fooBar at a/path, x2 and me@example.org (NASA).";
        let found: Vec<_> = words(text).map(|range| &text[range]).collect();
        assert_eq!(found, ["It’s", "well", "known", "at", "and", "NASA"]);
    }
}
