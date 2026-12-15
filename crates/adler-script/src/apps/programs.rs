use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use super::entry::{command_words, data_dirs, entries};

/// The app whose launcher starts `program`, an installed file's real path:
/// an app that runs it directly, else the one app that runs it with arguments
/// of its own, as a launcher that starts something else does.
pub(crate) fn app_running(program: &Path) -> Option<String> {
    let mut direct = None;
    let mut launchers = Vec::new();
    for (id, entry) in entries(&data_dirs()) {
        let Some(words) = entry.exec.as_deref().map(command_words) else {
            continue;
        };
        let Some((first, rest)) = words.split_first() else {
            continue;
        };
        if resolve(first).as_deref() != Some(program) {
            continue;
        }
        if rest.iter().all(|word| is_field_code(word)) {
            direct.get_or_insert(id);
        } else {
            launchers.push(id);
        }
    }
    direct.or_else(|| (launchers.len() == 1).then(|| launchers.remove(0)))
}

fn is_field_code(word: &str) -> bool {
    let mut characters = word.chars();
    characters.next() == Some('%')
        && characters
            .next()
            .is_some_and(|code| code.is_ascii_alphabetic())
        && characters.next().is_none()
}

fn resolve(word: &str) -> Option<PathBuf> {
    if word.contains('/') {
        return fs::canonicalize(word).ok();
    }
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|folder| folder.join(word))
        .find(|candidate| candidate.is_file())
        .and_then(|found| fs::canonicalize(found).ok())
}
