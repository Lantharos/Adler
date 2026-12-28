use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::entry::data_dirs;

pub(crate) const ICON_SIZES: [&str; 7] = [
    "scalable", "512x512", "256x256", "128x128", "96x96", "64x64", "48x48",
];
const SYMBOL_THEMES: [&str; 2] = ["Mochi", "Adwaita"];
const SYMBOL_CONTEXTS: [&str; 10] = [
    "status",
    "actions",
    "devices",
    "places",
    "apps",
    "categories",
    "mimetypes",
    "ui",
    "emotes",
    "legacy",
];
const STATUS_CONTEXTS: [&str; 5] = ["apps", "status", "devices", "categories", "actions"];
const SEARCH_DEPTH: usize = 4;
const MAX_SEARCH_ENTRIES: usize = 1024;

fn valid_icon_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains("..")
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
}

fn without_extension(icon: &str) -> &str {
    [".png", ".svg", ".xpm"]
        .iter()
        .find_map(|extension| icon.strip_suffix(extension))
        .unwrap_or(icon)
}

pub(crate) fn app_icon(dirs: &[PathBuf], icon: &str) -> Option<PathBuf> {
    if icon.is_empty() || icon.contains('\0') {
        return None;
    }
    let path = Path::new(icon);
    if path.is_absolute() {
        return path.is_file().then(|| path.to_owned());
    }
    let icon = without_extension(icon);
    if !valid_icon_name(icon) {
        return None;
    }
    for dir in dirs {
        for size in ICON_SIZES {
            for extension in ["svg", "png"] {
                let candidate = dir.join(format!("icons/hicolor/{size}/apps/{icon}.{extension}"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    for dir in dirs {
        for extension in ["svg", "png"] {
            let candidate = dir.join(format!("pixmaps/{icon}.{extension}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

pub(crate) fn unknown_app() -> Option<PathBuf> {
    static UNKNOWN: OnceLock<Option<PathBuf>> = OnceLock::new();
    UNKNOWN
        .get_or_init(|| {
            data_dirs()
                .iter()
                .map(|dir| {
                    dir.join("icons/Adwaita/scalable/mimetypes/application-x-executable.svg")
                })
                .find(|candidate| candidate.is_file())
        })
        .clone()
}

pub(crate) fn symbol(name: &str) -> Option<PathBuf> {
    symbol_in(&data_dirs(), name)
}

fn symbol_in(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    if !valid_icon_name(name) {
        return None;
    }
    let file = format!("{name}-symbolic.svg");
    for dir in dirs {
        for theme in SYMBOL_THEMES {
            for context in SYMBOL_CONTEXTS {
                let candidate = dir
                    .join(format!("icons/{theme}/symbolic/{context}"))
                    .join(&file);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

pub fn find_icon(name: &str, search: Option<&Path>) -> Option<PathBuf> {
    if name.is_empty() || name.contains('\0') {
        return None;
    }
    let path = Path::new(name);
    if path.is_absolute() {
        return path.is_file().then(|| path.to_owned());
    }
    if !valid_icon_name(name) {
        return None;
    }
    if let Some(found) = search.and_then(|folder| search_folder(folder, name)) {
        return Some(found);
    }
    let dirs = data_dirs();
    if let Some(plain) = name.strip_suffix("-symbolic") {
        return symbol_in(&dirs, plain);
    }
    for dir in &dirs {
        for size in ICON_SIZES {
            for context in STATUS_CONTEXTS {
                for extension in ["svg", "png"] {
                    let candidate =
                        dir.join(format!("icons/hicolor/{size}/{context}/{name}.{extension}"));
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }
    for dir in &dirs {
        for extension in ["svg", "png"] {
            let candidate = dir.join(format!("pixmaps/{name}.{extension}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    symbol_in(&dirs, name)
}

fn search_folder(folder: &Path, name: &str) -> Option<PathBuf> {
    let mut best_png: Option<(u64, PathBuf)> = None;
    let mut pending = vec![(folder.to_owned(), 0usize)];
    let mut visited = 0usize;
    while let Some((dir, depth)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > MAX_SEARCH_ENTRIES {
                return best_png.map(|(_, path)| path);
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() && depth < SEARCH_DEPTH {
                pending.push((path, depth + 1));
            } else if kind.is_file() && path.file_stem().is_some_and(|stem| stem == name) {
                match path.extension().and_then(|ext| ext.to_str()) {
                    Some("svg") => return Some(path),
                    Some("png") => {
                        let len = entry.metadata().map_or(0, |meta| meta.len());
                        if best_png.as_ref().is_none_or(|(best, _)| len > *best) {
                            best_png = Some((len, path));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    best_png.map(|(_, path)| path)
}
