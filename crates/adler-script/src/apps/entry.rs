use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) struct Entry {
    pub(crate) name: Option<String>,
    pub(crate) icon: Option<String>,
    pub(crate) exec: Option<String>,
    pub(crate) categories: Option<String>,
    pub(crate) shown: bool,
    pub(crate) file: Option<PathBuf>,
}

impl Entry {
    pub(crate) fn read(path: &Path) -> Option<Self> {
        Some(Self {
            file: Some(path.to_owned()),
            ..Self::parse(&fs::read_to_string(path).ok()?)
        })
    }

    pub(crate) fn parse(text: &str) -> Self {
        let mut entry = Self {
            name: None,
            icon: None,
            exec: None,
            categories: None,
            shown: true,
            file: None,
        };
        let mut in_main = false;
        for line in text.lines() {
            if line.starts_with('[') {
                in_main = line == "[Desktop Entry]";
                continue;
            }
            let Some((key, value)) = line.split_once('=').filter(|_| in_main) else {
                continue;
            };
            let field = match key {
                "Name" => &mut entry.name,
                "Icon" => &mut entry.icon,
                "Exec" => &mut entry.exec,
                "Categories" => &mut entry.categories,
                "NoDisplay" | "Hidden" => {
                    entry.shown &= value != "true";
                    continue;
                }
                "Type" => {
                    entry.shown &= value == "Application";
                    continue;
                }
                _ => continue,
            };
            field.get_or_insert_with(|| value.to_owned());
        }
        entry
    }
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
    let mut seen = HashMap::new();
    for path in desktop_files(dirs) {
        let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if !seen.contains_key(id)
            && let Some(entry) = Entry::read(&path)
        {
            seen.insert(id.to_owned(), entry);
        }
    }
    seen.into_iter().collect()
}

pub(crate) fn find_entry(dirs: &[PathBuf], app_id: &str) -> Option<PathBuf> {
    let file = format!("{app_id}.desktop");
    let entries = desktop_files(dirs);
    let named = |path: &&PathBuf| {
        path.file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(file.as_str()))
    };
    entries.iter().find(named).cloned().or_else(|| {
        entries
            .iter()
            .find(|path| {
                fs::read_to_string(path).is_ok_and(|text| {
                    text.lines()
                        .any(|line| line.strip_prefix("StartupWMClass=") == Some(app_id))
                })
            })
            .cloned()
    })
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
            '\\' if quoted => escaped = true,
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
    command_words(exec)
        .iter()
        .any(|word| matches!(word.as_str(), "%f" | "%F" | "%u" | "%U"))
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
    let encoded = &encoded[encoded.find('/')?..];
    let mut bytes = Vec::with_capacity(encoded.len());
    let mut rest = encoded.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        let decoded = (byte == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match decoded {
            Some(decoded) => {
                bytes.push(decoded);
                rest = &tail[2..];
            }
            None => {
                bytes.push(byte);
                rest = tail;
            }
        }
    }
    String::from_utf8(bytes).ok()
}
