use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const ICON_SIZES: [&str; 7] = [
    "scalable", "512x512", "256x256", "128x128", "96x96", "64x64", "48x48",
];

#[derive(Clone, Debug, Default)]
pub(crate) struct AppInfo {
    pub(crate) name: String,
    pub(crate) icon: Option<PathBuf>,
}

#[derive(Default)]
pub(crate) struct Apps {
    known: HashMap<String, AppInfo>,
}

impl Apps {
    pub(crate) fn info(&mut self, app_id: &str) -> &AppInfo {
        self.known.entry(app_id.to_owned()).or_insert_with(|| {
            lookup(app_id).unwrap_or_else(|| AppInfo {
                name: app_id.rsplit('.').next().unwrap_or(app_id).to_owned(),
                icon: None,
            })
        })
    }
}

fn data_dirs() -> Vec<PathBuf> {
    let home = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(".local/share")));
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

fn lookup(app_id: &str) -> Option<AppInfo> {
    let dirs = data_dirs();
    let entry = find_entry(&dirs, app_id)?;
    let (name, icon) = parse_entry(&fs::read_to_string(entry).ok()?);
    Some(AppInfo {
        name: name?,
        icon: icon.and_then(|icon| find_icon(&dirs, &icon)),
    })
}

fn find_entry(dirs: &[PathBuf], app_id: &str) -> Option<PathBuf> {
    let file = format!("{app_id}.desktop");
    let entries: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|dir| fs::read_dir(dir.join("applications")).ok())
        .flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "desktop")
        })
        .collect();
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

fn parse_entry(text: &str) -> (Option<String>, Option<String>) {
    let mut name = None;
    let mut icon = None;
    let mut in_main = false;
    for line in text.lines() {
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        if let Some(value) = line.strip_prefix("Name=") {
            name.get_or_insert_with(|| value.to_owned());
        } else if let Some(value) = line.strip_prefix("Icon=") {
            icon.get_or_insert_with(|| value.to_owned());
        }
    }
    (name, icon)
}

fn find_icon(dirs: &[PathBuf], icon: &str) -> Option<PathBuf> {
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
