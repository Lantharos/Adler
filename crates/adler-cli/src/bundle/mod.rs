//! Packages people can install, each holding the whole app.

mod appimage;
mod appimagetool;
mod deb;
mod languages;
mod links;
mod pinned;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use clap::ValueEnum;
use serde::Serialize;
use thermal_package::{
    icons,
    linux::{self, Architecture, Tree},
};

use crate::{
    build,
    project::Project,
    ui::{self, Step, tool},
};
use links::{Links, VULKAN, Version};

/// The folder below `/usr/lib` with every Adler app, where Luft looks for what an app declares.
const FRAMEWORK: &str = "adler";
/// The C library of Ubuntu 24.04, where the release workflow builds.
const WIDELY_USED: Version = Version::new(2, 39);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    /// One file that runs on any distribution, and what Schelf publishes
    #[value(name = "appimage")]
    AppImage,
    /// Debian, Ubuntu and their relatives
    Deb,
    /// Fedora, openSUSE and their relatives
    Rpm,
    /// An archive to unpack into ~/.local or /usr/local
    Tar,
}

impl Target {
    fn title(self) -> &'static str {
        match self {
            Self::AppImage => "AppImage",
            Self::Deb => "deb",
            Self::Rpm => "rpm",
            Self::Tar => "archive",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::AppImage => "AppImage",
            Self::Deb => "deb",
            Self::Rpm => "rpm",
            Self::Tar => "tar.zst",
        }
    }

    /// Says what packing will need and isn't there, before the long build.
    fn ready(self, project: &Project) -> Result<(), String> {
        let tool = match self {
            Self::AppImage | Self::Tar => return Ok(()),
            Self::Deb => {
                if linux::maintainer(&project.package).is_err() {
                    return Err("a deb names who to write to about the app. Set maintainer = \"Name <email>\" under [app] in App.toml".to_owned());
                }
                "dpkg-deb"
            }
            Self::Rpm => {
                if project.package.license.is_none() {
                    return Err("an rpm names the app's license. Set license = \"MIT\", or yours, under [app] in App.toml".to_owned());
                }
                "rpmbuild"
            }
        };
        match Command::new(tool).arg("--version").output() {
            Ok(_) => Ok(()),
            Err(_) => Err(format!(
                "packing the {} needs {tool}, which isn't installed",
                self.title()
            )),
        }
    }
}

/// What `--json` says about a package.
#[derive(Serialize)]
struct Bundled {
    target: Target,
    path: PathBuf,
    size: u64,
    /// The oldest C library it starts with.
    glibc: String,
}

pub fn run(
    project: &Project,
    targets: &[Target],
    out: Option<&Path>,
    json: bool,
) -> Result<(), String> {
    for target in targets {
        target.ready(project)?;
    }
    let program = build::release(project)?;
    let links = Links::of(&program)?;
    let built = program
        .parent()
        .expect("programs are in a folder")
        .join("bundle");
    let out = std::path::absolute(out.unwrap_or(&built)).map_err(|error| error.to_string())?;
    let mut bundled = Vec::new();
    for target in targets {
        let step = Step::start(format!("Packing the {}", target.title()));
        let artifact = pack(project, *target, &program, &links, &out, &step)?;
        let size = fs::metadata(&artifact)
            .map_err(|error| error.to_string())?
            .len();
        step.done(&format!("{}  {}", ui::shown(&artifact), ui::size(size)));
        bundled.push(Bundled {
            target: *target,
            path: artifact,
            size,
            glibc: links.glibc.to_string(),
        });
    }
    if links.glibc > WIDELY_USED {
        ui::hint(&format!(
            "Runs on systems with glibc {} or newer. Build on Ubuntu 24.04 to reach older ones.",
            links.glibc
        ));
    }
    if json {
        println!(
            "{}",
            serde_json::to_string(&bundled).expect("paths are text")
        );
    }
    Ok(())
}

fn pack(
    project: &Project,
    target: Target,
    program: &Path,
    links: &Links,
    out: &Path,
    step: &Step,
) -> Result<PathBuf, String> {
    let package = &project.package;
    let machine = Architecture::of(program)?.machine;
    let name = format!("{}-{}-{machine}", project.name, package.version);
    let artifact = out.join(format!("{name}.{}", target.extension()));
    let work = program
        .parent()
        .expect("programs are in a folder")
        .join("bundling")
        .join(target.title());
    if work.exists() {
        fs::remove_dir_all(&work).map_err(|error| error.to_string())?;
    }
    let tree = stage(project, program, work.join("root"), step)?;
    match target {
        Target::AppImage => {
            appimage::pack(package, &tree, project.updates.as_ref(), &artifact, step)?;
        }
        Target::Deb => deb::pack(package, &tree, links, &artifact)?,
        Target::Rpm => linux::rpm(package, &tree, &[VULKAN], &work, &artifact, &tool)?,
        Target::Tar => {
            let folder = work.join(&name);
            fs::rename(tree.root().join("usr"), &folder).map_err(|error| error.to_string())?;
            linux::tarball(&folder, &artifact, |_, _| {})?;
        }
    }
    fs::remove_dir_all(&work).map_err(|error| error.to_string())?;
    Ok(artifact)
}

/// Lays the app out as it is on a system it's installed on.
fn stage(project: &Project, program: &Path, root: PathBuf, step: &Step) -> Result<Tree, String> {
    let package = &project.package;
    let tree = Tree::new(root, FRAMEWORK, &package.id, &project.name);
    tree.place(program)?;
    let resources = tree.library().join("resources");
    fs::create_dir_all(&resources)
        .and_then(|()| fs::copy(project.root.join("App.toml"), resources.join("App.toml")))
        .map_err(|error| format!("couldn't copy App.toml: {error}"))?;
    languages::place(&resources, &crate::cache()?, step)?;
    if let Some(icon) = &package.icon {
        icons::write_set(&package.id, icon, &tree.share().join("icons/hicolor"))?;
    }
    tree.describe(package)?;
    Ok(tree)
}
