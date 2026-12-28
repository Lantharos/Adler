mod chosen;
mod defaults;
mod entry;
mod icons;
mod launch;
mod programs;
mod steam;
mod watch;
pub use watch::{AppChanges, AppWatch};

pub use chosen::{GLASS_LOOK, STYLED_NOW, own_icons, styled_icons};
pub use defaults::{app_in_category, default_app};
pub use entry::Action;
pub use icons::find_icon;
pub use launch::{open, run, set_launch_environment, spawn};
pub use programs::app_running;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use chosen::Chosen;
use entry::{Entry, command_words, commands, data_dirs, entries, find_and_read, opens_files};
use launch::Handed;
use programs::is_field_code;

const MAX_CACHED_APPS: usize = 1024;
const MAX_CACHED_SYMBOLS: usize = 512;

#[derive(Clone, Debug, Default)]
pub struct AppInfo {
    icon_name: Option<String>,
    pub comment: Option<String>,
    pub actions: Vec<Action>,
    pub name: String,
    pub generic_name: Option<String>,
    pub keywords: Vec<String>,
    pub icon: Option<PathBuf>,
    icon_chosen: bool,
    pub exec: Option<String>,
    pub opens_files: bool,
    pub categories: Vec<String>,
    pub file: Option<PathBuf>,
    folder: Option<PathBuf>,
    terminal: bool,
}

pub struct Listed {
    pub id: String,
    pub info: AppInfo,
}

#[derive(Default)]
pub struct Apps {
    known: HashMap<String, AppInfo>,
    chosen: Option<Chosen>,
    symbols: HashMap<String, Option<PathBuf>>,
}

impl Apps {
    pub fn info(&mut self, app_id: &str) -> &AppInfo {
        let app_id = app_id.strip_suffix(".desktop").unwrap_or(app_id);
        if !self.known.contains_key(app_id) {
            if self.known.len() >= MAX_CACHED_APPS {
                self.known.clear();
            }
            let chosen = self.chosen.get_or_insert_with(Chosen::read);
            let info = lookup(app_id, chosen).unwrap_or_else(|| AppInfo {
                name: app_id.rsplit('.').next().unwrap_or(app_id).to_owned(),
                icon: icons::unknown_app(),
                ..AppInfo::default()
            });
            self.known.insert(app_id.to_owned(), info);
        }
        &self.known[app_id]
    }

    pub fn set_language(&mut self, tag: &str) {
        entry::set_language(tag);
        self.known.clear();
    }

    pub fn symbol(&mut self, name: &str) -> Option<&PathBuf> {
        if !self.symbols.contains_key(name) {
            if self.symbols.len() >= MAX_CACHED_SYMBOLS {
                self.symbols.clear();
            }
            self.symbols.insert(name.to_owned(), icons::symbol(name));
        }
        self.symbols[name].as_ref()
    }

    pub fn all(&mut self) -> Vec<Listed> {
        let dirs = data_dirs();
        let chosen = self.chosen.get_or_insert_with(Chosen::read);
        let mut listed: Vec<Listed> = entries(&dirs)
            .into_iter()
            .filter(|(_, entry)| entry.shown && entry.exec.is_some())
            .filter_map(|(id, entry)| {
                let info = info_of(&dirs, &id, entry, chosen)?;
                self.known.insert(id.clone(), info.clone());
                Some(Listed { id, info })
            })
            .collect();
        listed.sort_by_cached_key(|app| app.info.name.to_lowercase());
        listed
    }

    pub fn launch(
        &mut self,
        app_id: &str,
        action: Option<&str>,
        uris: &[String],
        token: Option<&str>,
    ) {
        self.start(app_id, action, uris, Handed::token(token));
    }

    /// Opens an app the person had open before, handing it the keys of the
    /// windows it had so it can show in them what they showed.
    pub fn reopen(&mut self, app_id: &str, windows: Option<&str>, token: Option<&str>) {
        let handed = Handed {
            windows: windows.map(str::to_owned),
            ..Handed::token(token)
        };
        self.start(app_id, None, &[], handed);
    }

    fn start(&mut self, app_id: &str, action: Option<&str>, uris: &[String], handed: Handed) {
        let app_id = app_id.strip_suffix(".desktop").unwrap_or(app_id);
        let info = self.info(app_id);
        let exec = match action {
            Some(action) => info
                .actions
                .iter()
                .find(|listed| listed.id == action)
                .map(|listed| listed.exec.clone()),
            None => info.exec.clone(),
        };
        let Some(exec) = exec else {
            return;
        };
        let folder = info.folder.as_deref();
        for command in commands(&exec, uris) {
            let command = if info.terminal {
                in_terminal(command)
            } else {
                command
            };
            launch::start(app_id, Some(&info.name), &command, folder, handed.clone());
        }
    }
}

fn in_terminal(command: Vec<String>) -> Vec<String> {
    let Some((_, terminal)) = defaults::terminal() else {
        return command;
    };
    let words = command_words(terminal.exec.as_deref().unwrap_or_default());
    words
        .into_iter()
        .filter(|word| !is_field_code(word))
        .chain([terminal.terminal_flag.unwrap_or_else(|| "-e".to_owned())])
        .chain(command)
        .collect()
}

pub struct FoundApp {
    /// The desktop file's name without `.desktop`.
    pub id: Option<String>,
    pub name: String,
    pub icon: Option<PathBuf>,
}

pub fn find_app(app_id: &str) -> Option<FoundApp> {
    let app_id = app_id.strip_suffix(".desktop").unwrap_or(app_id);
    let info = lookup(app_id, &Chosen::read())?;
    Some(FoundApp {
        id: info
            .file
            .as_deref()
            .and_then(Path::file_stem)
            .and_then(|stem| stem.to_str())
            .map(str::to_owned),
        name: info.name,
        icon: info.icon,
    })
}

pub struct InstalledApp {
    pub id: String,
    pub icon_name: Option<String>,
}

pub fn installed_apps() -> Vec<InstalledApp> {
    let dirs = data_dirs();
    entries(&dirs)
        .into_iter()
        .filter(|(_, entry)| entry.installed && entry.exec.is_some())
        .map(|(id, entry)| InstalledApp {
            icon_name: entry.icon,
            id,
        })
        .collect()
}

pub fn data_folders() -> Vec<PathBuf> {
    data_dirs()
}

fn lookup(app_id: &str, chosen: &Chosen) -> Option<AppInfo> {
    let dirs = data_dirs();
    let Some(game) = steam::game_id(app_id) else {
        let (id, entry) = find_and_read(&dirs, app_id)?;
        return info_of(&dirs, &id, entry, chosen);
    };
    let (shown, hidden) = steam::launchers(&dirs, game);
    let (id, entry) = shown.or_else(|| steam::describe(game)).or(hidden)?;
    info_of(&dirs, &id, entry, chosen)
}

fn info_of(dirs: &[PathBuf], id: &str, entry: Entry, chosen: &Chosen) -> Option<AppInfo> {
    let mut name = entry.name?;
    let mut keywords = entry.keywords;
    if let Some(own) = chosen.name(id) {
        keywords.push(std::mem::replace(&mut name, own.clone()));
    }
    let icon = chosen.icon(id).cloned();
    Some(AppInfo {
        name,
        generic_name: entry.generic_name,
        comment: entry.comment,
        keywords,
        actions: entry.actions,
        icon_chosen: icon.is_some(),
        icon: icon.or_else(|| icons::app_icon(dirs, entry.icon.as_deref()?)),
        icon_name: entry.icon,
        opens_files: entry.exec.as_deref().is_some_and(opens_files),
        exec: entry.exec,
        categories: entry.categories,
        file: entry.file,
        folder: entry.folder,
        terminal: entry.terminal,
    })
}
