mod exec;
mod folders;

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

pub(crate) use exec::{command_words, commands, opens_files};
pub(crate) use folders::{
    cache_home, config_dirs, data_dirs, data_home, entries, find_and_read, list, read,
};

use crate::programs;

static LANGUAGES: RwLock<Vec<String>> = RwLock::new(Vec::new());

pub(crate) fn set_language(tag: &str) {
    *LANGUAGES.write().expect("never poisoned") = posix_names(tag);
}

fn posix_names(tag: &str) -> Vec<String> {
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or_default();
    let mut region = None;
    let mut modifier = None;
    for part in parts {
        match part {
            "Latn" => modifier = Some("latin"),
            "Cyrl" => modifier = Some("cyrillic"),
            _ if part.len() == 2 || part.len() == 3 => region = Some(part),
            _ => {}
        }
    }
    let mut names = Vec::new();
    if let (Some(region), Some(modifier)) = (region, modifier) {
        names.push(format!("{language}_{region}@{modifier}"));
    }
    if let Some(region) = region {
        names.push(format!("{language}_{region}"));
    }
    if let Some(modifier) = modifier {
        names.push(format!("{language}@{modifier}"));
    }
    names.push(language.to_owned());
    names
}

#[derive(Default)]
struct Localized {
    value: Option<String>,
    rank: usize,
}

impl Localized {
    fn offer(&mut self, rank: usize, value: &str) {
        if self.value.is_none() || rank < self.rank {
            self.value = Some(value.to_owned());
            self.rank = rank;
        }
    }
}

#[derive(Default)]
pub(crate) struct Entry {
    pub(crate) name: Option<String>,
    pub(crate) generic_name: Option<String>,
    pub(crate) comment: Option<String>,
    pub(crate) actions: Vec<Action>,
    pub(crate) keywords: Vec<String>,
    pub(crate) icon: Option<String>,
    pub(crate) exec: Option<String>,
    pub(crate) categories: Vec<String>,
    pub(crate) folder: Option<PathBuf>,
    pub(crate) terminal: bool,
    pub(crate) terminal_flag: Option<String>,
    pub(crate) shown: bool,
    pub(crate) installed: bool,
    pub(crate) file: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct Action {
    pub id: String,
    pub name: String,
    pub exec: String,
}

impl Entry {
    pub(crate) fn read(path: &Path) -> Option<Self> {
        Some(Self {
            file: Some(path.to_owned()),
            ..Self::parse(&fs::read_to_string(path).ok()?)
        })
    }

    pub(crate) fn parse(text: &str) -> Self {
        let languages = LANGUAGES.read().expect("never poisoned");
        let rank_of = |suffix: Option<&str>| match suffix {
            None => Some(languages.len()),
            Some(name) => languages.iter().position(|wanted| wanted == name),
        };
        let mut name = Localized::default();
        let mut generic_name = Localized::default();
        let mut keywords = Localized::default();
        let mut comment = Localized::default();
        let mut entry = Self {
            shown: true,
            installed: true,
            ..Self::default()
        };
        let mut group = Group::Other;
        let mut listed = Vec::new();
        let mut actions: HashMap<String, (Localized, Option<String>)> = HashMap::new();
        let mut only_shown_in = None;
        let mut not_shown_in = Vec::new();
        for line in text.lines().map(str::trim) {
            if let Some(name) = line
                .strip_prefix('[')
                .and_then(|line| line.strip_suffix(']'))
            {
                group = match name.strip_prefix("Desktop Action ") {
                    _ if name == "Desktop Entry" => Group::Main,
                    Some(action) => Group::Action(action.to_owned()),
                    None => Group::Other,
                };
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim_end(), value.trim_start());
            let (base, suffix) = match key.split_once('[') {
                Some((base, rest)) => (base, rest.strip_suffix(']')),
                None => (key, None),
            };
            match &group {
                Group::Other => continue,
                Group::Action(id) => {
                    if base == "Name"
                        && let Some(rank) = rank_of(suffix)
                    {
                        let (name, _) = actions.entry(id.clone()).or_default();
                        name.offer(rank, &unescape_value(value));
                    } else if key == "Exec" {
                        let (_, exec) = actions.entry(id.clone()).or_default();
                        *exec = Some(unescape_value(value));
                    }
                    continue;
                }
                Group::Main => {}
            }
            let localized = match base {
                "Comment" => Some(&mut comment),
                "Name" => Some(&mut name),
                "GenericName" => Some(&mut generic_name),
                "Keywords" => Some(&mut keywords),
                _ => None,
            };
            if let Some(localized) = localized {
                if let Some(rank) = rank_of(suffix) {
                    localized.offer(rank, &unescape_value(value));
                }
                continue;
            }
            let field = match key {
                "Actions" => {
                    listed = values(value);
                    continue;
                }
                "Categories" => {
                    if entry.categories.is_empty() {
                        entry.categories = values(value);
                    }
                    continue;
                }
                "OnlyShowIn" => {
                    only_shown_in = Some(values(value));
                    continue;
                }
                "NotShowIn" => {
                    not_shown_in = values(value);
                    continue;
                }
                "TryExec" => {
                    let found = programs::exists(&unescape_value(value));
                    entry.shown &= found;
                    entry.installed &= found;
                    continue;
                }
                "Terminal" => {
                    entry.terminal = value == "true";
                    continue;
                }
                "Path" => {
                    entry.folder = Some(unescape_value(value))
                        .filter(|folder| !folder.is_empty())
                        .map(PathBuf::from);
                    continue;
                }
                "Icon" => &mut entry.icon,
                "Exec" => &mut entry.exec,
                "TerminalArgExec" | "X-TerminalArgExec" => &mut entry.terminal_flag,
                "NoDisplay" => {
                    entry.shown &= value != "true";
                    continue;
                }
                "Hidden" => {
                    entry.shown &= value != "true";
                    entry.installed &= value != "true";
                    continue;
                }
                "Type" => {
                    entry.shown &= value == "Application";
                    entry.installed &= value == "Application";
                    continue;
                }
                _ => continue,
            };
            field.get_or_insert_with(|| unescape_value(value));
        }
        entry.shown &= shown_here(only_shown_in.as_deref(), &not_shown_in);
        entry.name = name.value;
        entry.generic_name = generic_name.value;
        entry.comment = comment.value;
        entry.keywords = keywords.value.as_deref().map(values).unwrap_or_default();
        entry.actions = listed
            .into_iter()
            .filter_map(|id| {
                let (name, exec) = actions.remove(&id)?;
                Some(Action {
                    id,
                    name: name.value?,
                    exec: exec?,
                })
            })
            .collect();
        entry
    }
}

fn shown_here(only: Option<&[String]>, not: &[String]) -> bool {
    let desktops = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    for desktop in desktops.split(':') {
        let listed = |names: &[String]| names.iter().any(|name| name == desktop);
        if only.is_some_and(listed) {
            return true;
        }
        if listed(not) {
            return false;
        }
    }
    only.is_none()
}

enum Group {
    Main,
    Action(String),
    Other,
}

/// The keys and values written under `[group]`.
pub(crate) fn group_values<'a>(
    text: &'a str,
    group: &str,
) -> impl Iterator<Item = (&'a str, String)> {
    let header = format!("[{group}]");
    text.lines()
        .map(str::trim)
        .skip_while(move |line| *line != header)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim_end(), unescape_value(value.trim_start())))
}

fn unescape_value(value: &str) -> String {
    if !value.contains('\\') {
        return value.to_owned();
    }
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

pub(crate) fn values(value: &str) -> Vec<String> {
    value
        .split(';')
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Entry;

    #[test]
    fn reads_how_to_start_a_program_and_when_to_offer_it() {
        let written = "[Desktop Entry]\nType = Application\nName = Top\nExec = top\n\
             Terminal = true\nPath = /srv/top\n";
        let entry = Entry::parse(written);
        assert_eq!(entry.name.as_deref(), Some("Top"));
        assert_eq!(entry.exec.as_deref(), Some("top"));
        assert_eq!(entry.folder.as_deref(), Some("/srv/top".as_ref()));
        assert!(entry.terminal && entry.shown);
        for unwanted in ["OnlyShowIn=Elsewhere;", "TryExec=/nowhere/top"] {
            assert!(!Entry::parse(&format!("{written}{unwanted}\n")).shown);
        }
    }
}
