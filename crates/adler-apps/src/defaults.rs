use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::entry::{Entry, config_dirs, data_dirs, entries, read, values};
use crate::launch::is_own;

const DEFAULTS: &str = "[Default Applications]";
const ADDED: &str = "[Added Associations]";
const CACHE: &str = "[MIME Cache]";

pub fn default_app(mime: &str) -> Option<String> {
    let lists = lists();
    let caches: Vec<PathBuf> = data_dirs()
        .iter()
        .map(|dir| dir.join("applications/mimeinfo.cache"))
        .collect();
    [(&lists, DEFAULTS), (&lists, ADDED), (&caches, CACHE)]
        .into_iter()
        .flat_map(|(files, section)| files.iter().map(move |file| (file, section)))
        .flat_map(|(file, section)| listed(file, section, mime))
        .find(|id| usable(id))
}

pub fn app_in_category(category: &str) -> Option<String> {
    first(category).map(|(id, _)| id)
}

pub(crate) fn terminal() -> Option<(String, Entry)> {
    first("TerminalEmulator")
}

pub(crate) fn handler(uri: &str) -> Option<String> {
    let (scheme, _) = uri.split_once(':')?;
    let named = scheme.starts_with(|first: char| first.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+-.".contains(&byte));
    (named && scheme != "file")
        .then(|| default_app(&format!("x-scheme-handler/{}", scheme.to_lowercase())))
        .flatten()
}

fn first(category: &str) -> Option<(String, Entry)> {
    entries(&data_dirs())
        .into_iter()
        .filter(|(_, entry)| {
            entry.shown
                && entry.exec.is_some()
                && entry.categories.iter().any(|listed| listed == category)
        })
        .min_by(|(id, _), (other, _)| (!is_own(id), id).cmp(&(!is_own(other), other)))
}

fn usable(id: &str) -> bool {
    read(&data_dirs(), id).is_some_and(|entry| entry.installed && entry.exec.is_some())
}

fn lists() -> Vec<PathBuf> {
    let desktops = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let names: Vec<String> = desktops
        .split(':')
        .filter(|desktop| !desktop.is_empty())
        .map(|desktop| format!("{}-mimeapps.list", desktop.to_lowercase()))
        .chain(["mimeapps.list".to_owned()])
        .collect();
    config_dirs()
        .into_iter()
        .chain(data_dirs().iter().map(|dir| dir.join("applications")))
        .flat_map(|dir| {
            names
                .iter()
                .map(|name| dir.join(name))
                .collect::<Vec<PathBuf>>()
        })
        .collect()
}

fn listed(file: &Path, section: &str, key: &str) -> Vec<String> {
    let Ok(text) = fs::read_to_string(file) else {
        return Vec::new();
    };
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == section;
        } else if inside
            && let Some((name, value)) = line.split_once('=')
            && name.trim() == key
        {
            return values(value)
                .iter()
                .map(|id| id.trim())
                .map(|id| id.strip_suffix(".desktop").unwrap_or(id).to_owned())
                .collect();
        }
    }
    Vec::new()
}
