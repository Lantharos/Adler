use std::{
    collections::HashSet,
    fs,
    ops::BitOr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc::Sender},
};

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use super::Event;
use crate::project::Project;

/// What has to be done about changed files.
#[derive(Clone, Copy, Default)]
pub struct Change {
    pub rust: bool,
    pub messages: bool,
    pub icon: bool,
}

impl BitOr for Change {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self {
            rust: self.rust || other.rust,
            messages: self.messages || other.messages,
            icon: self.icon || other.icon,
        }
    }
}

/// The files that decide what the app is, apart from the interface's, which the bundler follows.
pub struct Sources {
    watcher: RecommendedWatcher,
    places: Arc<Mutex<Places>>,
    watched: HashSet<PathBuf>,
}

struct Places {
    /// Folders with nothing but Rust code.
    rust: HashSet<PathBuf>,
    messages: PathBuf,
    target: PathBuf,
    icon: Option<PathBuf>,
    /// Single files the Rust side is built from, here or in the crates beside it.
    files: HashSet<PathBuf>,
}

impl Places {
    /// Whether a file the program was built from is the Rust side's. The build writes some itself,
    /// and the running app follows its interface and messages without being built again.
    fn decides(&self, file: &Path) -> bool {
        let interface = file
            .extension()
            .is_some_and(|extension| extension == "ts" || extension == "tsx");
        !interface && !file.starts_with(&self.target) && !file.starts_with(&self.messages)
    }

    fn change(&self, path: &Path) -> Change {
        Change {
            rust: self.files.contains(path)
                || path.ancestors().any(|folder| self.rust.contains(folder))
                    && path.extension().is_some_and(|extension| extension == "rs"),
            messages: path.starts_with(&self.messages),
            icon: self.icon.as_deref() == Some(path),
        }
    }
}

impl Sources {
    pub fn watch(project: &Project, sender: Sender<Event>) -> Result<Self, String> {
        let root = &project.root;
        let places = Arc::new(Mutex::new(Places {
            rust: [root.join("src")].into(),
            messages: root.join(crate::check::MESSAGES),
            target: project.target.clone(),
            icon: project.package.icon.clone(),
            files: ["App.toml", "Cargo.toml", "build.rs"]
                .map(|name| root.join(name))
                .into(),
        }));
        let known = places.clone();
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let Ok(event) = event else { return };
            if !writes(&event.kind) {
                return;
            }
            let places = known.lock().expect("nothing panics with the places");
            let change = event
                .paths
                .iter()
                .map(|path| places.change(path))
                .fold(Change::default(), BitOr::bitor);
            if change.rust || change.messages || change.icon {
                let _ = sender.send(Event::Changed(change));
            }
        })
        .map_err(unwatched)?;
        let mut sources = Self {
            watcher,
            places,
            watched: HashSet::new(),
        };
        sources.add(root, RecursiveMode::NonRecursive)?;
        sources.add(&root.join("src"), RecursiveMode::Recursive)?;
        sources.follow_messages()?;
        if let Some(folder) = project.package.icon.as_deref().and_then(Path::parent) {
            sources.add(folder, RecursiveMode::NonRecursive)?;
        }
        Ok(sources)
    }

    /// Follows the folder with the messages, as soon as there is one.
    pub fn follow_messages(&mut self) -> Result<(), String> {
        let folder = self
            .places
            .lock()
            .expect("nothing panics with the places")
            .messages
            .clone();
        if folder.is_dir() && !self.watched.contains(&folder) {
            self.add(&folder, RecursiveMode::Recursive)?;
        }
        Ok(())
    }

    /// Follows every file the program was built from, which Cargo lists beside it.
    pub fn follow_program(&mut self, program: &Path) {
        let listed = fs::read_to_string(program.with_extension("d")).unwrap_or_default();
        let files: Vec<PathBuf> = {
            let places = self.places.lock().expect("nothing panics with the places");
            dependencies(&listed)
                .filter(|file| places.decides(file))
                .collect()
        };
        for folder in files.iter().filter_map(|file| file.parent()) {
            let _ = self.add(folder, RecursiveMode::NonRecursive);
        }
        self.places
            .lock()
            .expect("nothing panics with the places")
            .files
            .extend(files);
    }

    /// Follows the app's crates and the ones it takes from folders beside it, for when a mistake in
    /// one of them keeps the first program from being built.
    pub fn follow_crates(&mut self, crates: impl IntoIterator<Item = PathBuf>) {
        for folder in crates {
            let source = folder.join("src");
            if self.add(&source, RecursiveMode::Recursive).is_ok() {
                self.places
                    .lock()
                    .expect("nothing panics with the places")
                    .rust
                    .insert(source);
            }
        }
    }

    fn add(&mut self, folder: &Path, mode: RecursiveMode) -> Result<(), String> {
        let covered = folder
            .ancestors()
            .any(|folder| self.watched.contains(folder));
        if covered && mode == RecursiveMode::NonRecursive {
            return Ok(());
        }
        self.watcher.watch(folder, mode).map_err(unwatched)?;
        if mode == RecursiveMode::Recursive {
            self.watched.insert(folder.to_owned());
        }
        Ok(())
    }
}

fn unwatched(error: notify::Error) -> String {
    format!("couldn't follow the app's files: {error}")
}

fn writes(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
    )
}

/// The files in what Cargo writes next to a program: `program: file file`, with spaces in names
/// escaped.
fn dependencies(listed: &str) -> impl Iterator<Item = PathBuf> {
    let (_, files) = listed
        .lines()
        .next()
        .and_then(|line| line.split_once(": "))
        .unwrap_or_default();
    let mut names = vec![String::new()];
    let mut characters = files.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => names.last_mut().unwrap().extend(characters.next()),
            ' ' => names.push(String::new()),
            _ => names.last_mut().unwrap().push(character),
        }
    }
    names
        .into_iter()
        .filter(|name| !name.is_empty())
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_lists_what_a_program_is_made_of() {
        let listed = "/a/target/debug/notes: /a/src/main.rs /my\\ crates/shared/src/lib.rs\n";
        assert_eq!(
            dependencies(listed).collect::<Vec<_>>(),
            [
                Path::new("/a/src/main.rs"),
                Path::new("/my crates/shared/src/lib.rs")
            ]
        );
    }
}
