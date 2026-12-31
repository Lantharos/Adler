use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use crate::entry::{cache_home, data_home, group_values};

pub(crate) const NAMES: &str = "app-names";
const NAMES_GROUP: &str = "Names";
const ICONS: &str = "app-icons";
const VERSION: char = '~';
const PICTURES: [&str; 2] = ["png", "svg"];

/// The link in [`styled_icons`] to the folder with the icons shown now.
pub const STYLED_NOW: &str = "current";

/// What the folders in [`styled_icons`] start with when their icons are plates
/// of glass, which Rina glass bends around.
pub const GLASS_LOOK: &str = "glass-";

/// The names and icons shown for apps in place of the ones they come with.
#[derive(Default)]
pub(crate) struct Chosen {
    names: HashMap<String, String>,
    icons: HashMap<String, PathBuf>,
}

impl Chosen {
    pub(crate) fn read() -> Self {
        let mut icons = own_icons();
        icons.extend(styled());
        Self {
            names: own_names(),
            icons,
        }
    }

    pub(crate) fn name(&self, id: &str) -> Option<&String> {
        self.names.get(id)
    }

    pub(crate) fn icon(&self, id: &str) -> Option<&PathBuf> {
        self.icons.get(id)
    }
}

/// Where Luft keeps what the person changed about their apps.
pub(crate) fn own_folder() -> Option<PathBuf> {
    data_home().map(|home| home.join("luft"))
}

pub(crate) fn own_icons_folder() -> Option<PathBuf> {
    own_folder().map(|folder| folder.join(ICONS))
}

/// Where the icons drawn in the chosen style are kept, a folder for each look
/// they had, with [`STYLED_NOW`] linking to the one to show.
pub fn styled_icons() -> Option<PathBuf> {
    cache_home().map(|home| home.join("kestrel").join(ICONS))
}

/// The icons the person picked for apps, by the app's ID.
pub fn own_icons() -> HashMap<String, PathBuf> {
    own_icons_folder()
        .into_iter()
        .flat_map(|folder| pictures(&folder))
        .filter_map(|(name, path)| {
            let (id, _) = name.rsplit_once(VERSION)?;
            Some((id.to_owned(), path))
        })
        .collect()
}

fn styled() -> Vec<(String, PathBuf)> {
    styled_icons()
        .and_then(|folder| fs::canonicalize(folder.join(STYLED_NOW)).ok())
        .map(|folder| pictures(&folder))
        .unwrap_or_default()
}

fn pictures(folder: &Path) -> Vec<(String, PathBuf)> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|file| {
            let path = file.path();
            let kind = path.extension().and_then(OsStr::to_str)?;
            if !PICTURES.contains(&kind) {
                return None;
            }
            Some((path.file_stem()?.to_str()?.to_owned(), path))
        })
        .collect()
}

fn own_names() -> HashMap<String, String> {
    own_folder()
        .and_then(|folder| fs::read_to_string(folder.join(NAMES)).ok())
        .map(|text| {
            group_values(&text, NAMES_GROUP)
                .filter_map(|(id, name)| Some((id.strip_suffix(".desktop")?.to_owned(), name)))
                .collect()
        })
        .unwrap_or_default()
}
