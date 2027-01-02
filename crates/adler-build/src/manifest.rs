use std::path::{Path, PathBuf};

use serde::Deserialize;
use thermal_apps::manifest::AppFile;

use crate::{Error, at, read, watch};

const ENTRY: &str = "app/main.tsx";
const BINDINGS: &str = "app/commands.ts";
const MESSAGES: &str = "locales";

/// One app of a [`Build`](crate::Build). Paths start at the folder with `Cargo.toml`, and the ones
/// in an `App.toml` at the folder that is in.
#[derive(Clone, Debug)]
pub struct App {
    toml: Option<PathBuf>,
    known: Known,
}

/// What is known about an app.
#[derive(Clone, Debug)]
pub(crate) struct Known {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) size: [u32; 2],
    pub(crate) min_size: [u32; 2],
    pub(crate) single_instance: bool,
    pub(crate) sign_in_arguments: Vec<String>,
    pub(crate) entry: PathBuf,
    pub(crate) bindings: Option<PathBuf>,
    pub(crate) messages: Vec<PathBuf>,
}

/// What Adler adds to `App.toml`.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Sections {
    window: WindowSection,
    interface: InterfaceSection,
}

#[derive(Deserialize)]
#[serde(default)]
struct WindowSection {
    title: Option<String>,
    width: u32,
    height: u32,
    min_width: u32,
    min_height: u32,
    single_instance: bool,
}

impl Default for WindowSection {
    fn default() -> Self {
        Self {
            title: None,
            width: 960,
            height: 640,
            min_width: 0,
            min_height: 0,
            single_instance: true,
        }
    }
}

#[derive(Deserialize)]
#[serde(default)]
struct InterfaceSection {
    entry: PathBuf,
}

impl Default for InterfaceSection {
    fn default() -> Self {
        Self {
            entry: ENTRY.into(),
        }
    }
}

impl App {
    /// An app that an `App.toml` describes. What is set here besides counts more.
    pub fn from_toml(path: impl Into<PathBuf>) -> Self {
        Self {
            toml: Some(path.into()),
            ..Self::new("", "")
        }
    }

    /// An app without an `App.toml`, by its id and name.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        let window = WindowSection::default();
        Self {
            toml: None,
            known: Known {
                id: id.into(),
                title: title.into(),
                size: [window.width, window.height],
                min_size: [window.min_width, window.min_height],
                single_instance: window.single_instance,
                sign_in_arguments: Vec::new(),
                entry: ENTRY.into(),
                bindings: None,
                messages: Vec::new(),
            },
        }
    }

    /// The file its interface starts with, which is `app/main.tsx` otherwise.
    pub fn entry(mut self, path: impl Into<PathBuf>) -> Self {
        self.known.entry = path.into();
        self
    }

    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.known.size = [width, height];
        self
    }

    pub fn min_size(mut self, width: u32, height: u32) -> Self {
        self.known.min_size = [width, height];
        self
    }

    /// Lets it run more than once.
    pub fn many_instances(mut self) -> Self {
        self.known.single_instance = false;
        self
    }

    /// What starts it at sign-in passes it these, such as `--background`.
    pub fn sign_in_arguments(
        mut self,
        arguments: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.known.sign_in_arguments = arguments.into_iter().map(Into::into).collect();
        self
    }

    /// Where the TypeScript module for its commands goes.
    pub fn bindings(mut self, path: impl Into<PathBuf>) -> Self {
        self.known.bindings = Some(path.into());
        self
    }

    /// Adds a folder with its messages, one folder in it for each language.
    pub fn messages(mut self, folder: impl Into<PathBuf>) -> Self {
        self.known.messages.push(folder.into());
        self
    }

    /// Reads what there is to read, and makes every path a full one.
    pub(crate) fn read(self, root: &Path) -> Result<Known, Error> {
        let mut known = self.known;
        known.entry = root.join(&known.entry);
        known.bindings = known.bindings.map(|path| root.join(path));
        for folder in &mut known.messages {
            *folder = root.join(&*folder);
        }
        let Some(toml) = self.toml else {
            return Ok(known);
        };
        let path = root.join(toml);
        watch(&path);
        let folder = path.parent().expect("a file is in a folder");
        let described = describe(&read(&path)?).map_err(|error| at(&path, error))?;
        let messages = folder.join(MESSAGES);
        if messages.is_dir() {
            known.messages.push(messages);
        }
        Ok(Known {
            entry: folder.join(described.entry),
            bindings: known
                .bindings
                .or(described.bindings.map(|path| folder.join(path))),
            messages: known.messages,
            ..described
        })
    }
}

/// What an `App.toml` says, with the paths as they are in it.
fn describe(toml: &str) -> Result<Known, Error> {
    let (file, sections, unknown) = AppFile::parse::<Sections>(toml)?;
    if let Some(key) = unknown.first() {
        return Err(format!("`{key}` means nothing here").into());
    }
    let window = sections.window;
    let name = file.app.name.ok_or("`app.name` is missing")?;
    Ok(Known {
        id: file.app.id.ok_or("`app.id` is missing")?,
        title: window.title.unwrap_or(name),
        size: [window.width, window.height],
        min_size: [window.min_width, window.min_height],
        single_instance: window.single_instance,
        sign_in_arguments: file
            .app
            .autostart_arguments
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_owned)
            .collect(),
        entry: sections.interface.entry,
        bindings: Some(
            file.bindings
                .map_or_else(|| BINDINGS.into(), |bindings| bindings.path.into()),
        ),
        messages: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::describe;

    #[test]
    fn sections_of_both_kinds_are_read() {
        let app = describe(
            r#"
            [app]
            id = "org.example.Notes"
            name = "Notes"
            [window]
            width = 400
            min_width = 300
            single_instance = false
            [sandbox]
            "#,
        )
        .unwrap();
        assert_eq!(app.title, "Notes");
        assert_eq!((app.size, app.min_size), ([400, 640], [300, 0]));
        assert!(!app.single_instance);
    }

    #[test]
    fn a_misspelled_key_is_named() {
        let toml = "[app]\nid = \"a.b\"\nname = \"A\"\n[window]\nwidht = 400\n";
        let error = describe(toml).unwrap_err().to_string();
        assert!(error.contains("window.widht"), "{error}");
    }
}
