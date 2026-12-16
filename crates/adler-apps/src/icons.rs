use std::path::{Path, PathBuf};

use super::entry::data_dirs;

const ICON_SIZES: [&str; 7] = [
    "scalable", "512x512", "256x256", "128x128", "96x96", "64x64", "48x48",
];
const SYMBOL_THEMES: [&str; 2] = ["Mochi", "Adwaita"];
const SYMBOL_CONTEXTS: [&str; 9] = [
    "status",
    "actions",
    "devices",
    "places",
    "apps",
    "categories",
    "mimetypes",
    "ui",
    "legacy",
];

pub(crate) fn app_icon(dirs: &[PathBuf], icon: &str) -> Option<PathBuf> {
    let path = Path::new(icon);
    if path.is_absolute() {
        return path.exists().then(|| path.to_owned());
    }
    let themed = dirs.iter().flat_map(|dir| {
        ICON_SIZES.iter().flat_map(move |size| {
            ["svg", "png"]
                .map(|extension| dir.join(format!("icons/hicolor/{size}/apps/{icon}.{extension}")))
        })
    });
    let pixmaps = dirs.iter().flat_map(|dir| {
        ["svg", "png"].map(|extension| dir.join(format!("pixmaps/{icon}.{extension}")))
    });
    themed.chain(pixmaps).find(|candidate| candidate.exists())
}

pub(crate) fn unknown_app() -> Option<PathBuf> {
    data_dirs()
        .iter()
        .map(|dir| dir.join("icons/Adwaita/scalable/mimetypes/application-x-executable.svg"))
        .find(|candidate| candidate.exists())
}

pub(crate) fn symbol(name: &str) -> Option<PathBuf> {
    let file = format!("{name}-symbolic.svg");
    data_dirs()
        .iter()
        .flat_map(|dir| {
            SYMBOL_THEMES.iter().flat_map(move |theme| {
                SYMBOL_CONTEXTS
                    .iter()
                    .map(move |context| dir.join(format!("icons/{theme}/symbolic/{context}")))
            })
        })
        .map(|folder| folder.join(&file))
        .find(|candidate| Path::exists(candidate))
}

const STATUS_CONTEXTS: [&str; 5] = ["apps", "status", "devices", "categories", "actions"];
const SEARCH_DEPTH: usize = 4;

pub fn find_icon(name: &str, search: Option<&Path>) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    let path = Path::new(name);
    if path.is_absolute() {
        return path.exists().then(|| path.to_owned());
    }
    if let Some(found) = search.and_then(|folder| search_folder(folder, name)) {
        return Some(found);
    }
    if let Some(plain) = name.strip_suffix("-symbolic") {
        return symbol(plain);
    }
    let dirs = data_dirs();
    let themed = dirs.iter().flat_map(|dir| {
        ICON_SIZES.iter().flat_map(move |size| {
            STATUS_CONTEXTS.iter().flat_map(move |context| {
                ["svg", "png"].map(|extension| {
                    dir.join(format!("icons/hicolor/{size}/{context}/{name}.{extension}"))
                })
            })
        })
    });
    let pixmaps = dirs.iter().flat_map(|dir| {
        ["svg", "png"].map(|extension| dir.join(format!("pixmaps/{name}.{extension}")))
    });
    themed
        .chain(pixmaps)
        .find(|candidate| candidate.exists())
        .or_else(|| symbol(name))
}

fn search_folder(folder: &Path, name: &str) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut pending = vec![(folder.to_owned(), 0)];
    while let Some((dir, depth)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && depth < SEARCH_DEPTH {
                pending.push((path, depth + 1));
            } else if path.file_stem().is_some_and(|stem| stem == name)
                && path
                    .extension()
                    .is_some_and(|extension| extension == "svg" || extension == "png")
            {
                found.push(path);
            }
        }
    }
    let size = |path: &PathBuf| path.metadata().map_or(0, |meta| meta.len());
    found
        .iter()
        .find(|path| path.extension().is_some_and(|extension| extension == "svg"))
        .or_else(|| found.iter().max_by_key(|path| size(path)))
        .cloned()
}
