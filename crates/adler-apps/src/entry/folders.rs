use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use super::Entry;

const EXTENSION: &str = ".desktop";

fn home(variable: &str, folder: &str) -> Option<PathBuf> {
    env::var_os(variable)
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(folder)))
}

fn with_system(home: Option<PathBuf>, variable: &str, system: &str) -> Vec<PathBuf> {
    let system = env::var(variable).unwrap_or_else(|_| system.to_owned());
    home.into_iter()
        .chain(
            system
                .split(':')
                .filter(|dir| !dir.is_empty())
                .map(PathBuf::from),
        )
        .collect()
}

pub(crate) fn data_home() -> Option<PathBuf> {
    home("XDG_DATA_HOME", ".local/share")
}

pub(crate) fn cache_home() -> Option<PathBuf> {
    home("XDG_CACHE_HOME", ".cache")
}

pub(crate) fn data_dirs() -> Vec<PathBuf> {
    with_system(data_home(), "XDG_DATA_DIRS", "/usr/local/share:/usr/share")
}

pub(crate) fn config_dirs() -> Vec<PathBuf> {
    with_system(
        home("XDG_CONFIG_HOME", ".config"),
        "XDG_CONFIG_DIRS",
        "/etc/xdg",
    )
}

pub(crate) type Named = Vec<(String, PathBuf)>;

#[derive(Default)]
pub(crate) struct Listing {
    files: Named,
    pub(crate) folders: Named,
}

pub(crate) fn list(folder: &Path, prefix: &str) -> Listing {
    let mut listing = Listing::default();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if let Some(stem) = name.strip_suffix(EXTENSION) {
            let id = format!("{prefix}{stem}");
            listing.files.push((id, entry.path()));
        } else if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let prefix = format!("{prefix}{name}-");
            listing.folders.push((prefix, entry.path()));
        }
    }
    listing
}

fn desktop_files(dirs: &[PathBuf]) -> Named {
    let mut files = Vec::new();
    for dir in dirs {
        let mut pending = vec![(String::new(), dir.join("applications"))];
        while let Some((prefix, folder)) = pending.pop() {
            let listing = list(&folder, &prefix);
            files.extend(listing.files);
            pending.extend(listing.folders);
        }
    }
    files
}

pub(crate) fn entries(dirs: &[PathBuf]) -> Vec<(String, Entry)> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for (id, path) in desktop_files(dirs) {
        if !seen.contains(&id)
            && let Some(entry) = Entry::read(&path)
        {
            seen.insert(id.clone());
            result.push((id, entry));
        }
    }
    result
}

fn read_direct(dirs: &[PathBuf], app_id: &str) -> Option<Entry> {
    if app_id.is_empty() || app_id.contains(['/', '\0']) {
        return None;
    }
    let file = format!("applications/{app_id}{EXTENSION}");
    dirs.iter().find_map(|dir| Entry::read(&dir.join(&file)))
}

pub(crate) fn read(dirs: &[PathBuf], app_id: &str) -> Option<Entry> {
    read_direct(dirs, app_id).or_else(|| {
        let nested = app_id.contains('-').then(|| desktop_files(dirs))?;
        let (_, path) = nested.iter().find(|(id, _)| id == app_id)?;
        Entry::read(path)
    })
}

pub(crate) fn find_and_read(dirs: &[PathBuf], app_id: &str) -> Option<(String, Entry)> {
    if let Some(entry) = read_direct(dirs, app_id) {
        return Some((app_id.to_owned(), entry));
    }
    let files = desktop_files(dirs);
    if let Some((id, path)) = files.iter().find(|(id, _)| id.eq_ignore_ascii_case(app_id)) {
        return Some((id.clone(), Entry::read(path)?));
    }
    for (id, path) in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if window_class(&text) == Some(app_id) {
            let entry = Entry {
                file: Some(path),
                ..Entry::parse(&text)
            };
            return Some((id, entry));
        }
    }
    None
}

fn window_class(text: &str) -> Option<&str> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == "StartupWMClass")
        .map(|(_, value)| value.trim())
}
