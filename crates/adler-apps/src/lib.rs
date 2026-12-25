mod entry;
mod icons;
mod programs;
mod steam;
mod watch;
pub use watch::{AppChanges, AppWatch};

pub use entry::Action;
pub use icons::find_icon;
pub use programs::app_running;

use std::collections::HashMap;
use std::env;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::RwLock;

use entry::{Entry, commands, data_dirs, entries, find_and_read, opens_files};

const MAX_CACHED_APPS: usize = 1024;
const MAX_CACHED_SYMBOLS: usize = 512;

static LAUNCH_ENVIRONMENT: RwLock<Vec<(String, String)>> = RwLock::new(Vec::new());

pub fn set_launch_environment(variables: Vec<(String, String)>) {
    *LAUNCH_ENVIRONMENT.write().expect("never poisoned") = variables;
}

#[derive(Clone, Debug, Default)]
pub struct AppInfo {
    icon_name: Option<String>,
    pub comment: Option<String>,
    pub actions: Vec<Action>,
    pub name: String,
    pub generic_name: Option<String>,
    pub keywords: Vec<String>,
    pub icon: Option<PathBuf>,
    pub exec: Option<String>,
    pub opens_files: bool,
    pub categories: Vec<String>,
    pub file: Option<PathBuf>,
}

pub struct Listed {
    pub id: String,
    pub info: AppInfo,
}

#[derive(Default)]
pub struct Apps {
    known: HashMap<String, AppInfo>,
    symbols: HashMap<String, Option<PathBuf>>,
}

impl Apps {
    pub fn info(&mut self, app_id: &str) -> &AppInfo {
        let app_id = app_id.strip_suffix(".desktop").unwrap_or(app_id);
        if !self.known.contains_key(app_id) {
            if self.known.len() >= MAX_CACHED_APPS {
                self.known.clear();
            }
            let info = lookup(app_id).unwrap_or_else(|| AppInfo {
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

    pub fn launch(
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

pub struct FoundApp {
    /// The desktop file's name without `.desktop`.
    pub id: Option<String>,
    pub name: String,
    pub icon: Option<PathBuf>,
}

pub fn find_app(app_id: &str) -> Option<FoundApp> {
    let info = lookup(app_id.strip_suffix(".desktop").unwrap_or(app_id))?;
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

fn lookup(app_id: &str) -> Option<AppInfo> {
    let dirs = data_dirs();
    let Some(game) = steam::game_id(app_id) else {
        return info_of(&dirs, find_and_read(&dirs, app_id)?);
    };
    let (shown, hidden) = steam::launchers(&dirs, game);
    let entry = shown.or_else(|| steam::describe(game)).or(hidden)?;
    info_of(&dirs, entry)
}

fn info_of(dirs: &[PathBuf], entry: Entry) -> Option<AppInfo> {
    Some(AppInfo {
        name: entry.name?,
        generic_name: entry.generic_name,
        comment: entry.comment,
        keywords: entry.keywords,
        actions: entry.actions,
        icon: entry
            .icon
            .as_deref()
            .and_then(|icon| icons::app_icon(dirs, icon)),
        icon_name: entry.icon,
        opens_files: entry.exec.as_deref().is_some_and(opens_files),
        exec: entry.exec,
        categories: entry.categories,
        file: entry.file,
    })
}

pub fn spawn(command: &[String], token: Option<&str>) {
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
        .envs(
            LAUNCH_ENVIRONMENT
                .read()
                .expect("never poisoned")
                .iter()
                .map(|(name, value)| (name, value)),
        )
        .stdin(Stdio::null());
    if let Some(token) = token {
        command
            .env("XDG_ACTIVATION_TOKEN", token)
            .env("DESKTOP_STARTUP_ID", token);
    }
    unsafe {
        command.pre_exec(|| match libc::fork() {
            -1 => Err(io::Error::last_os_error()),
            0 => {
                let _ = libc::setsid();
                Ok(())
            }
            _ => libc::_exit(0),
        });
    }
    match command.spawn() {
        Ok(mut child) => {
            let _ = child.wait();
        }
        Err(error) => eprintln!("adler: couldn't start {}: {error}", program.display()),
    }
}
