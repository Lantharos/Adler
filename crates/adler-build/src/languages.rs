use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::{Error, at, read, watch};

const SOURCE: &str = "en";

/// Every message of an app in one language.
pub(crate) struct Language {
    pub(crate) tag: String,
    pub(crate) source: String,
}

/// Puts an app's messages together with the ones it shares with others, which come first so that the
/// app's own take their place. The app speaks the languages its own messages are in, and English.
pub(crate) fn gather(shared: &[PathBuf], own: &[PathBuf]) -> Result<Vec<Language>, Error> {
    let mut tags = BTreeSet::new();
    for folder in own {
        for entry in fs::read_dir(folder).map_err(|error| at(folder, error))? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                tags.insert(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    tags.remove(SOURCE);
    let folders = || shared.iter().chain(own);
    folders().for_each(|folder| watch(folder));
    std::iter::once(SOURCE.to_owned())
        .chain(tags)
        .map(|tag| {
            let mut source = String::new();
            for folder in folders() {
                append(&folder.join(&tag), &mut source)?;
            }
            Ok(Language { tag, source })
        })
        .collect()
}

/// The messages of the folders in English, which everything else is a translation of.
pub(crate) fn english(folders: &[PathBuf]) -> Result<String, Error> {
    let mut source = String::new();
    for folder in folders {
        append(&folder.join(SOURCE), &mut source)?;
    }
    Ok(source)
}

fn append(folder: &Path, source: &mut String) -> Result<(), Error> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Ok(());
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ftl"))
        .collect();
    files.sort();
    for file in files {
        source.push_str(&read(&file)?);
        source.push('\n');
    }
    Ok(())
}
