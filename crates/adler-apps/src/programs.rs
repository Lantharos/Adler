use std::env;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::entry::{command_words, data_dirs, entries};

pub fn app_running(program: &Path) -> Option<String> {
    let folders = path_folders();
    let mut launchers = Vec::new();
    for (id, entry) in entries(&data_dirs()) {
        if !entry.installed {
            continue;
        }
        let Some(words) = entry.exec.as_deref().map(command_words) else {
            continue;
        };
        let Some((first, rest)) = words.split_first() else {
            continue;
        };
        let found = find(first, &folders).and_then(|found| fs::canonicalize(found).ok());
        if found.as_deref() != Some(program) {
            continue;
        }
        if rest.iter().all(|word| is_field_code(word)) {
            return Some(id);
        }
        launchers.push(id);
    }
    (launchers.len() == 1).then(|| launchers.remove(0))
}

pub(crate) fn is_field_code(word: &str) -> bool {
    let mut characters = word.chars();
    characters.next() == Some('%')
        && characters
            .next()
            .is_some_and(|code| code.is_ascii_alphabetic())
        && characters.next().is_none()
}

fn is_executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && (meta.mode() & 0o111) != 0)
}

pub(crate) fn find(word: &str, folders: &[PathBuf]) -> Option<PathBuf> {
    if word.contains('/') {
        let path = PathBuf::from(word);
        return is_executable(&path).then_some(path);
    }
    folders
        .iter()
        .map(|folder| folder.join(word))
        .find(|candidate| is_executable(candidate))
}

pub(crate) fn exists(word: &str) -> bool {
    find(word, &path_folders()).is_some()
}

pub(crate) fn folders(path: impl AsRef<OsStr>) -> Vec<PathBuf> {
    env::split_paths(&path).collect()
}

pub(crate) fn path_folders() -> Vec<PathBuf> {
    env::var_os("PATH").map(folders).unwrap_or_default()
}
