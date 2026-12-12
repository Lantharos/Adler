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
