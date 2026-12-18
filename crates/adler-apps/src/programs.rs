use std::env;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::entry::{command_words, data_dirs, entries};

pub fn app_running(program: &Path) -> Option<String> {
    let path_dirs: Vec<PathBuf> = env::var_os("PATH")
        .map(|path| env::split_paths(&path).collect())
        .unwrap_or_default();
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
        if resolve(first, &path_dirs).as_deref() != Some(program) {
            continue;
        }
        if rest.iter().all(|word| is_field_code(word)) {
            return Some(id);
        }
        launchers.push(id);
    }
    (launchers.len() == 1).then(|| launchers.remove(0))
}

fn is_field_code(word: &str) -> bool {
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

fn resolve(word: &str, path_dirs: &[PathBuf]) -> Option<PathBuf> {
    if word.contains('/') {
        let path = Path::new(word);
        return is_executable(path)
            .then(|| fs::canonicalize(path).ok())
            .flatten();
    }
    path_dirs
        .iter()
        .map(|folder| folder.join(word))
        .find(|candidate| is_executable(candidate))
        .and_then(|found| fs::canonicalize(found).ok())
}
