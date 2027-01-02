use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use spellbook::Dictionary;

/// This many words say which alphabets a dictionary is about.
const LOOKED_AT: usize = 2000;

/// What a language knows.
pub(super) struct Words {
    dictionary: Dictionary,
    alphabets: Vec<u32>,
}

impl Words {
    fn new(aff: &str, dic: &str) -> Option<Self> {
        let dictionary = Dictionary::new(aff, dic).ok()?;
        let letters = dic.lines().take(LOOKED_AT).filter_map(letter);
        let mut alphabets: Vec<u32> = letters.map(alphabet).collect();
        alphabets.sort_unstable();
        alphabets.dedup();
        Some(Self {
            dictionary,
            alphabets,
        })
    }

    /// Whether a word is right, as far as the language can tell: what is written in an alphabet it
    /// doesn't use isn't wrong.
    pub(super) fn allows(&self, word: &str) -> bool {
        let own = letter(word).is_some_and(|letter| self.alphabets.contains(&alphabet(letter)));
        !own || self.dictionary.check(word)
    }

    pub(super) fn suggest(&self, word: &str, found: &mut Vec<String>) {
        self.dictionary.suggest(word, found);
    }
}

fn letter(word: &str) -> Option<char> {
    word.chars().find(|character| character.is_alphabetic())
}

/// Tells alphabets apart, each by a place in Unicode where its letters are.
fn alphabet(letter: char) -> u32 {
    match u32::from(letter) {
        0..0x370 | 0x1e00..0x1f00 => 0,
        0x370..0x400 | 0x1f00..0x2000 => 0x370,
        0x400..0x530 => 0x400,
        0x590..0x600 => 0x590,
        0x600..0x780 | 0xfb50..0xfe00 | 0xfe70..0xff00 => 0x600,
        other => other & !0x7f,
    }
}

/// The dictionary of a language, which every document shares.
pub(super) fn dictionary(language: &str) -> Option<Arc<Words>> {
    type Read = HashMap<String, Option<Arc<Words>>>;
    static READ: LazyLock<Mutex<Read>> = LazyLock::new(Mutex::default);
    let mut read = READ.lock().unwrap();
    if let Some(known) = read.get(language) {
        return known.clone();
    }
    let found = find(language).and_then(|path| {
        let aff = latin_or_utf8(std::fs::read(path.with_extension("aff")).ok()?);
        let dic = latin_or_utf8(std::fs::read(&path).ok()?);
        Words::new(&aff, &dic).map(Arc::new)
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
