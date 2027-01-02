//! The app the command works on, as its App.toml and Cargo.toml describe it.

mod updates;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use serde::Deserialize;
use thermal_apps::{
    id_from_name,
    manifest::{AppFile, FILE_NAME},
};
use thermal_package::{CargoPackage, Identity, Package};

pub use updates::Updates;

use crate::build;

const DEFAULT_ENTRY: &str = "app/main.tsx";

pub struct Project {
    /// The folder of App.toml.
    pub root: PathBuf,
    /// Cargo's folder for what it builds.
    pub target: PathBuf,
    pub package: Package,
    /// The Cargo package, and the program it builds.
    pub name: String,
    /// The app's first TypeScript file.
    pub entry: PathBuf,
    /// The TypeScript module written from the Rust side.
    pub bindings: Option<PathBuf>,
    pub updates: Option<Updates>,
}

#[derive(Default, Deserialize)]
struct Sections {
    #[serde(default)]
    interface: Interface,
}

#[derive(Default, Deserialize)]
struct Interface {
    entry: Option<String>,
}

impl Project {
    /// The project whose App.toml is in `folder` or the closest folder around it.
    pub fn find(folder: &Path) -> Result<Self, String> {
        let folder =
            fs::canonicalize(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        let root = folder
            .ancestors()
            .find(|folder| folder.join(FILE_NAME).is_file())
            .ok_or("there's no App.toml here. `adler new` starts an app")?;
        Self::read(root)
    }

    fn read(root: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(root.join(FILE_NAME))
            .map_err(|error| format!("couldn't read App.toml: {error}"))?;
        let (file, sections, _) = AppFile::parse::<Sections>(&text)
            .map_err(|error| format!("App.toml: {}", error.to_string().trim_end()))?;
        if let Some(sandbox) = file.sandbox {
            sandbox
                .resolve()
                .map_err(|error| format!("App.toml: {error}"))?;
        }
        let cargo = CargoPackage::read(&root.join("Cargo.toml"))?;
        let name = cargo.string("name")?;
        let app_name = file.app.name.clone().unwrap_or_else(|| name.clone());
        let identity = Identity {
            id: file
                .app
                .id
                .clone()
                .unwrap_or_else(|| id_from_name(&app_name)),
            name: app_name,
            version: file.app.version.clone(),
        };
        Ok(Self {
            package: Package::resolve(identity, file.app, &cargo, root)?,
            name,
            entry: root.join(sections.interface.entry.as_deref().unwrap_or(DEFAULT_ENTRY)),
            bindings: file.bindings.map(|bindings| root.join(bindings.path)),
            updates: Updates::resolve(file.updates)?,
            target: Metadata::read(root, &["--no-deps"])?.target_directory,
            root: root.to_owned(),
        })
    }

    /// The folder a development build keeps its interface in.
    pub fn development(&self) -> PathBuf {
        self.target.join("adler").join(&self.name)
    }

    /// The folders of the crates that aren't downloaded, the app's own among them.
    pub fn crates(&self) -> Result<Vec<PathBuf>, String> {
        Ok(Metadata::read(&self.root, &[])?
            .packages
            .into_iter()
            .filter(|package| package.source.is_none())
            .filter_map(|package| package.manifest_path.parent().map(Path::to_owned))
            .collect())
    }

    /// The bundled interface that a development build shows.
    pub fn interface(&self) -> PathBuf {
        self.development().join(build::APP).with_extension("js")
    }
}

#[derive(Deserialize)]
struct Metadata {
    target_directory: PathBuf,
    packages: Vec<Member>,
}

#[derive(Deserialize)]
struct Member {
    manifest_path: PathBuf,
    /// Where it comes from, which is nowhere for a crate in a folder.
    source: Option<String>,
}

impl Metadata {
    fn read(root: &Path, arguments: &[&str]) -> Result<Self, String> {
        let output = Command::new("cargo")
            .args(["metadata", "--format-version=1"])
            .args(arguments)
            .current_dir(root)
            .output()
            .map_err(|error| format!("couldn't run cargo: {error}. See https://rustup.rs"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr)
                .trim()
                .trim_start_matches("error: ")
                .to_owned());
        }
        serde_json::from_slice(&output.stdout).map_err(|error| format!("cargo metadata: {error}"))
    }
}
