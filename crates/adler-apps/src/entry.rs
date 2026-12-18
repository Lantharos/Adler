use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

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
        for line in text.lines() {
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
                    listed = list(value);
                    continue;
                }
                "Categories" => {
                    if entry.categories.is_empty() {
                        entry.categories = list(value);
                    }
                    continue;
                }
                "Icon" => &mut entry.icon,
                "Exec" => &mut entry.exec,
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
        entry.name = name.value;
        entry.generic_name = generic_name.value;
        entry.comment = comment.value;
        entry.keywords = keywords.value.as_deref().map(list).unwrap_or_default();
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

enum Group {
    Main,
    Action(String),
    Other,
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

fn list(value: &str) -> Vec<String> {
    value
        .split(';')
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(crate) fn data_home() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(".local/share")))
}

pub(crate) fn data_dirs() -> Vec<PathBuf> {
    let home = data_home();
    let system =
        env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".to_owned());
    home.into_iter()
        .chain(
            system
                .split(':')
                .filter(|dir| !dir.is_empty())
                .map(PathBuf::from),
        )
        .collect()
}

fn desktop_files(dirs: &[PathBuf]) -> Vec<PathBuf> {
    dirs.iter()
        .filter_map(|dir| fs::read_dir(dir.join("applications")).ok())
        .flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "desktop")
        })
        .collect()
}

pub(crate) fn entries(dirs: &[PathBuf]) -> Vec<(String, Entry)> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for path in desktop_files(dirs) {
        let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if !seen.contains(id)
            && let Some(entry) = Entry::read(&path)
        {
            seen.insert(id.to_owned());
            result.push((id.to_owned(), entry));
        }
    }
    result
}

pub(crate) fn find_and_read(dirs: &[PathBuf], app_id: &str) -> Option<Entry> {
    if !app_id.is_empty()
        && !app_id.contains('/')
        && !app_id.contains('\0')
        && app_id != "."
        && app_id != ".."
    {
        let file = format!("{app_id}.desktop");
        for dir in dirs {
            let direct = dir.join("applications").join(&file);
            if direct.is_file()
                && let Some(entry) = Entry::read(&direct)
            {
                return Some(entry);
            }
        }
    }
    let file = format!("{app_id}.desktop");
    let paths = desktop_files(dirs);
    if let Some(path) = paths.iter().find(|path| {
        path.file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(file.as_str()))
    }) {
        return Entry::read(path);
    }
    for path in &paths {
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        if text
            .lines()
            .any(|line| line.strip_prefix("StartupWMClass=") == Some(app_id))
        {
            return Some(Entry {
                file: Some(path.clone()),
                ..Entry::parse(&text)
            });
        }
    }
    None
}

pub(crate) fn command_words(exec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut escaped = false;
    let mut started = false;
    for character in exec.chars() {
        match character {
            _ if escaped => {
                word.push(character);
                escaped = false;
            }
            '\\' => {
                escaped = true;
                started = true;
            }
            '"' => {
                quoted = !quoted;
                started = true;
            }
            ' ' | '\t' if !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            _ => {
                word.push(character);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

pub(crate) fn opens_files(exec: &str) -> bool {
    let bytes = exec.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'%' {
            let next = bytes[i + 1];
            if matches!(next, b'f' | b'F' | b'u' | b'U') {
                return true;
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    false
}

pub(crate) fn commands(exec: &str, uris: &[String]) -> Vec<Vec<String>> {
    let words = command_words(exec);
    let paths: Vec<String> = uris.iter().filter_map(|uri| local_path(uri)).collect();
    let has = |code: &str| words.iter().any(|word| word == code);
    let singles: &[String] = if has("%f") {
        &paths
    } else if has("%u") {
        uris
    } else {
        &[]
    };
    if singles.len() <= 1 {
        return vec![expand(&words, singles, uris, &paths)];
    }
    singles
        .chunks(1)
        .map(|one| expand(&words, one, uris, &paths))
        .collect()
}

fn expand(words: &[String], one: &[String], uris: &[String], paths: &[String]) -> Vec<String> {
    words
        .iter()
        .flat_map(|word| match word.as_str() {
            "%f" | "%u" => one.to_vec(),
            "%F" => paths.to_vec(),
            "%U" => uris.to_vec(),
            _ if word.len() == 2 && word.starts_with('%') && word != "%%" => Vec::new(),
            _ => vec![word.replace("%%", "%")],
        })
        .collect()
}

fn local_path(uri: &str) -> Option<String> {
    let encoded = uri.strip_prefix("file://")?;
    let slash = encoded.find('/')?;
    let authority = &encoded[..slash];
    if !authority.is_empty() && !authority.eq_ignore_ascii_case("localhost") {
        return None;
    }
    let encoded = &encoded[slash..];
    let encoded = encoded.split(['?', '#']).next().unwrap_or(encoded);
    let mut bytes = Vec::with_capacity(encoded.len());
    let mut rest = encoded.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        let decoded = (byte == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match decoded {
            Some(0) => return None,
            Some(decoded) => {
                bytes.push(decoded);
                rest = &tail[2..];
            }
            None => {
                if byte == 0 {
                    return None;
                }
                bytes.push(byte);
                rest = tail;
            }
        }
    }
    String::from_utf8(bytes).ok()
}
