mod entry;
mod icons;
mod steam;

pub use icons::find_icon;

use std::collections::HashMap;
use std::env;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;

use entry::{Action, Entry, commands, data_dirs, entries, find_entry, opens_files};

#[derive(Clone, Debug, Default)]
pub(crate) struct AppInfo {
    pub(crate) name: String,
    pub(crate) generic_name: Option<String>,
    pub(crate) comment: Option<String>,
    pub(crate) keywords: Vec<String>,
    pub(crate) categories: Vec<String>,
    pub(crate) actions: Vec<Action>,
    pub(crate) icon: Option<PathBuf>,
    pub(crate) exec: Option<String>,
    pub(crate) opens_files: bool,
    pub(crate) file: Option<PathBuf>,
}

pub(crate) struct Listed {
    pub(crate) id: String,
    pub(crate) info: AppInfo,
}

#[derive(Default)]
pub(crate) struct Apps {
    known: HashMap<String, AppInfo>,
    symbols: HashMap<String, Option<PathBuf>>,
}

impl Apps {
    pub(crate) fn info(&mut self, app_id: &str) -> &AppInfo {
        let app_id = app_id.strip_suffix(".desktop").unwrap_or(app_id);
        self.known.entry(app_id.to_owned()).or_insert_with(|| {
            lookup(app_id).unwrap_or_else(|| AppInfo {
                name: app_id.rsplit('.').next().unwrap_or(app_id).to_owned(),
                ..AppInfo::default()
            })
        })
    }

    pub(crate) fn symbol(&mut self, name: &str) -> Option<&PathBuf> {
        self.symbols
            .entry(name.to_owned())
            .or_insert_with(|| icons::symbol(name))
            .as_ref()
    }

    pub(crate) fn all(&mut self) -> Vec<Listed> {
        let dirs = data_dirs();
        let mut listed: Vec<Listed> = entries(&dirs)
            .into_iter()
            .filter(|(_, entry)| entry.shown && entry.exec.is_some())
            .filter_map(|(id, entry)| {
                let info = info_of(&dirs, entry)?;
                self.known.insert(id.clone(), info.clone());
                Some(Listed { id, info })
            })
            .collect();
        listed.sort_by_cached_key(|app| app.info.name.to_lowercase());
        listed
    }

    pub(crate) fn launch(
        &mut self,
        app_id: &str,
        action: Option<&str>,
        uris: &[String],
        token: Option<&str>,
    ) {
        let info = self.info(app_id);
        let exec = match action {
            Some(action) => info
                .actions
                .iter()
                .find(|listed| listed.id == action)
                .map(|listed| listed.exec.clone()),
            None => info.exec.clone(),
        };
        if let Some(exec) = exec {
            for command in commands(&exec, uris) {
                start(&command, token);
            }
        }
    }
}

fn lookup(app_id: &str) -> Option<AppInfo> {
    let dirs = data_dirs();
    let Some(game) = steam::game_id(app_id) else {
        return info_of(&dirs, Entry::read(&find_entry(&dirs, app_id)?)?);
    };
    let entry = steam::launcher(&dirs, game, true)
        .or_else(|| steam::describe(game))
        .or_else(|| steam::launcher(&dirs, game, false))?;
    info_of(&dirs, entry)
}

fn info_of(dirs: &[PathBuf], entry: Entry) -> Option<AppInfo> {
    Some(AppInfo {
        name: entry.name?,
        generic_name: entry.generic_name,
        comment: entry.comment,
        keywords: entry.keywords,
        categories: entry.categories,
        actions: entry.actions,
        icon: entry.icon.and_then(|icon| icons::app_icon(dirs, &icon)),
        opens_files: entry.exec.as_deref().is_some_and(opens_files),
        exec: entry.exec,
        file: entry.file,
    })
}

pub(crate) fn spawn(command: &[String], token: Option<&str>) {
    start(command, token);
}

fn start(command: &[String], token: Option<&str>) {
    let Some((program, arguments)) = command.split_first() else {
        return;
    };
    let beside = env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(program)))
        .filter(|path| !program.contains('/') && path.is_file());
    let program = beside.unwrap_or_else(|| PathBuf::from(program));
    let mut command = Command::new(&program);
    command
        .args(arguments)
        .process_group(0)
        .stdin(Stdio::null());
    if let Some(token) = token {
        command
            .env("XDG_ACTIVATION_TOKEN", token)
            .env("DESKTOP_STARTUP_ID", token);
    }
    match command.spawn() {
        Ok(mut child) => {
            thread::spawn(move || child.wait());
        }
        Err(error) => eprintln!("adler: couldn't start {}: {error}", program.display()),
    }
}
