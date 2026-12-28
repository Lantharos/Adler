use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use super::entry::{Entry, data_home, entries};

const STEAM_CLASS: &str = "steam_app_";
const GAME_URI: &str = "steam://rungameid/";
const FLATPAK_FOLDER: &str = ".var/app/com.valvesoftware.Steam/.local/share/Steam";
const LIBRARY_ART: [&str; 5] = [
    "library_600x900.jpg",
    "library_capsule.jpg",
    "logo.png",
    "library_header.jpg",
    "header.jpg",
];

pub(crate) fn game_id(app_id: &str) -> Option<&str> {
    app_id
        .strip_prefix(STEAM_CLASS)
        .filter(|id| !id.is_empty() && *id != "0" && id.bytes().all(|byte| byte.is_ascii_digit()))
}

type Launcher = (String, Entry);

pub(crate) fn launchers(dirs: &[PathBuf], game: &str) -> (Option<Launcher>, Option<Launcher>) {
    let mut shown = None;
    let mut hidden = None;
    for (id, entry) in entries(dirs) {
        if entry.exec.as_deref().and_then(launched_game) != Some(game) {
            continue;
        }
        if entry.shown {
            if shown.is_none() {
                shown = Some((id, entry));
                break;
            }
        } else if hidden.is_none() {
            hidden = Some((id, entry));
        }
    }
    (shown, hidden)
}

pub(crate) fn describe(game: &str) -> Option<Launcher> {
    let (name, icon) = find_game(game)?;
    let text = desktop_entry(game, &name, icon.as_deref());
    let id = format!("{STEAM_CLASS}{game}");
    let file = data_home()?
        .join("applications")
        .join(format!("{id}.desktop"));
    if fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
        let dir = file.parent()?;
        let staging = dir.join(format!(".{id}.{}.tmp", std::process::id()));
        let written = fs::create_dir_all(dir)
            .and_then(|()| {
                OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&staging)
            })
            .and_then(|mut tmp| tmp.write_all(text.as_bytes()))
            .and_then(|()| fs::rename(&staging, &file));
        if let Err(error) = written {
            let _ = fs::remove_file(&staging);
            eprintln!("adler: couldn't describe Steam game {game}: {error}");
        }
    }
    let entry = Entry {
        file: Some(file),
        ..Entry::parse(&text)
    };
    Some((id, entry))
}

fn launched_game(exec: &str) -> Option<&str> {
    let game = &exec[exec.find(GAME_URI)? + GAME_URI.len()..];
    Some(&game[..game.bytes().take_while(u8::is_ascii_digit).count()])
}

fn desktop_entry(game: &str, name: &str, icon: Option<&str>) -> String {
    let icon = icon
        .map(|icon| format!("Icon={}\n", escape(icon)))
        .unwrap_or_default();
    format!(
        "[Desktop Entry]\nType=Application\nName={}\n{icon}Exec=gio open {GAME_URI}{game}\nCategories=Game;\nNoDisplay=true\n",
        escape(name)
    )
}

fn escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
}

fn find_game(game: &str) -> Option<(String, Option<String>)> {
    steam_folders().into_iter().find_map(|folder| {
        let name = installed_name(&folder, game)?;
        let icon = themed_icon(game).or_else(|| cached_icon(&folder, game));
        Some((name, icon))
    })
}

fn steam_folders() -> Vec<PathBuf> {
    let home = env::var_os("HOME").map(PathBuf::from);
    [
        home.as_ref().map(|home| home.join(FLATPAK_FOLDER)),
        data_home().map(|data| data.join("Steam")),
        home.as_ref().map(|home| home.join(".steam/steam")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn libraries(folder: &Path) -> Vec<PathBuf> {
    let listed =
        fs::read_to_string(folder.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    let mut libraries = vec![folder.to_owned()];
    for path in vdf_values(&listed, "path").into_iter().map(PathBuf::from) {
        if !libraries.contains(&path) {
            libraries.push(path);
        }
    }
    libraries
}

fn installed_name(folder: &Path, game: &str) -> Option<String> {
    libraries(folder).iter().find_map(|library| {
        let manifest =
            fs::read_to_string(library.join(format!("steamapps/appmanifest_{game}.acf"))).ok()?;
        vdf_values(&manifest, "name").into_iter().next()
    })
}

fn themed_icon(game: &str) -> Option<String> {
    let name = format!("steam_icon_{game}");
    let theme = data_home()?.join("icons/hicolor");
    fs::read_dir(&theme)
        .ok()?
        .flatten()
        .any(|size| size.path().join(format!("apps/{name}.png")).exists())
        .then_some(name)
}

fn cached_icon(folder: &Path, game: &str) -> Option<String> {
    let cache = folder.join("appcache/librarycache").join(game);
    let names = listed(&cache);
    if let Some(icon) = names.iter().find(|name| hashed(name, ".jpg")) {
        return Some(cache.join(icon).to_string_lossy().into_owned());
    }
    let mut art: Vec<(String, PathBuf)> = names
        .iter()
        .map(|name| (name.clone(), cache.join(name)))
        .collect();
    for nested in names.iter().filter(|name| hashed(name, "")) {
        let nested = cache.join(nested);
        art.extend(
            listed(&nested)
                .into_iter()
                .map(|name| (name.clone(), nested.join(name))),
        );
    }
    LIBRARY_ART.iter().find_map(|wanted| {
        art.iter()
            .rev()
            .find(|(name, _)| name == wanted)
            .map(|(_, path)| path.to_string_lossy().into_owned())
    })
}

fn hashed(name: &str, extension: &str) -> bool {
    name.strip_suffix(extension).is_some_and(|hash| {
        hash.len() == 40
            && hash
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

fn listed(folder: &Path) -> Vec<String> {
    fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default()
}

fn vdf_values(text: &str, key: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut chars = text.chars().peekable();
    let mut pending_key: Option<String> = None;
    let mut depth = 0usize;
    while let Some(character) = chars.next() {
        match character {
            '{' => {
                pending_key = None;
                depth += 1;
            }
            '}' => {
                pending_key = None;
                depth = depth.saturating_sub(1);
            }
            '/' if chars.peek() == Some(&'/') => {
                for comment in chars.by_ref() {
                    if comment == '\n' {
                        break;
                    }
                }
            }
            '"' => {
                let mut value = String::new();
                while let Some(next) = chars.next() {
                    match next {
                        '\\' => {
                            if let Some(escaped) = chars.next() {
                                value.push(escaped);
                            }
                        }
                        '"' => break,
                        _ => value.push(next),
                    }
                }
                if let Some(entry_key) = pending_key.take() {
                    if entry_key.eq_ignore_ascii_case(key) && depth <= 2 {
                        found.push(value);
                    }
                } else {
                    pending_key = Some(value);
                }
            }
            _ => {}
        }
    }
    found
}
