//! Builds the interfaces of a program from its build script.
//!
//! An app with an `App.toml` needs nothing but `fn main() { adler_build::build() }` there.
//! [`Build`] is for programs that hold several apps.

mod bundler;
mod languages;
mod manifest;
mod written;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fmt, fs};

pub use manifest::App;

type Error = Box<dyn std::error::Error>;

/// Builds the app that `App.toml` describes, for `adler::app!()`.
pub fn build() {
    Build::new().app("app", App::from_toml("App.toml")).run();
}

/// A program with several apps in it, each with its own interface.
///
/// ```no_run
/// use adler_build::{App, Build};
///
/// Build::new()
///     .app("notes", App::from_toml("notes/App.toml"))
///     .app("clock", App::new("org.example.Clock", "Clock").entry("clock/main.tsx"))
///     .run();
/// ```
///
/// `adler::app!("clock")` then starts one of them.
#[derive(Default)]
pub struct Build {
    apps: Vec<(String, App)>,
    interfaces: Vec<(String, PathBuf)>,
    messages: Vec<PathBuf>,
}

impl Build {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an app under the name that `adler::app!` asks for.
    pub fn app(mut self, name: impl Into<String>, app: App) -> Self {
        self.apps.push((name.into(), app));
        self
    }

    /// Adds an interface for a program that makes its own windows with `adler-shell`. It becomes
    /// `<name>.js` and `<name>.code` in `OUT_DIR`.
    pub fn interface(mut self, name: impl Into<String>, entry: impl Into<PathBuf>) -> Self {
        self.interfaces.push((name.into(), entry.into()));
        self
    }

    /// Adds a folder with messages that all of the apps use, one folder in it for each language.
    pub fn messages(mut self, folder: impl Into<PathBuf>) -> Self {
        self.messages.push(folder.into());
        self
    }

    /// Builds everything, and tells Cargo when to do so again. Mistakes end the build, with the file
    /// and line they are at.
    pub fn run(self) {
        if let Err(error) = self.try_run() {
            for line in error.to_string().lines() {
                println!("cargo::error={line}");
            }
        }
    }

    fn try_run(self) -> Result<(), Error> {
        let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
        let out = PathBuf::from(env::var("OUT_DIR")?);
        let mut apps = Vec::with_capacity(self.apps.len());
        for (name, app) in self.apps {
            apps.push((name, app.read(&root)?));
        }
        let mut entries: BTreeMap<&str, PathBuf> = apps
            .iter()
            .map(|(name, app)| (name.as_str(), app.entry.clone()))
            .collect();
        for (name, entry) in &self.interfaces {
            entries.insert(name, root.join(entry));
        }
        let plugins = bundler::bundle(&root, &out, &entries)?;
        let shared: Vec<PathBuf> = self
            .messages
            .iter()
            .map(|folder| root.join(folder))
            .collect();
        let before: Vec<PathBuf> = plugins.iter().chain(&shared).cloned().collect();
        for (name, app) in &apps {
            let languages = languages::gather(&before, &app.messages)?;
            let declared = languages::english(&[&shared[..], &app.messages].concat())?;
            written::write(&out, name, app, &languages, &declared)?;
        }
        Ok(())
    }
}

/// Makes Cargo build again when a file, or anything in a folder, changes.
fn watch(path: &Path) {
    println!("cargo::rerun-if-changed={}", path.display());
}

/// Whether this is a build to work on the app with.
fn development() -> bool {
    env::var("PROFILE").is_ok_and(|profile| profile == "debug")
}

fn read(path: &Path) -> Result<String, Error> {
    fs::read_to_string(path).map_err(|error| at(path, error))
}

fn at(path: &Path, error: impl fmt::Display) -> Error {
    format!("{}: {error}", path.display()).into()
}
