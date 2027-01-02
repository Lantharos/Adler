use std::{path::PathBuf, process::Command};

use thermal_apps::AppEnvironment;

use crate::{
    project::Project,
    ui::{self, Step},
};

/// Has a build leave the interface out.
const DEVELOPMENT: &str = "ADLER_DEV";
/// Has a development build read its interface from a file, and again whenever that changes.
pub const INTERFACE: &str = "ADLER_INTERFACE";
/// What the app is called in its program.
pub const APP: &str = "app";

/// Builds the app as people get it.
pub fn release(project: &Project) -> Result<PathBuf, String> {
    let mut cargo = cargo(project, AppEnvironment::Production);
    cargo
        .arg("--release")
        .env("CARGO_PROFILE_RELEASE_STRIP", "true");
    run(project, &mut cargo)
}

/// Builds the app as it is while it's being made.
pub fn debug(project: &Project) -> Result<PathBuf, String> {
    run(project, &mut cargo(project, AppEnvironment::Development))
}

/// Builds the app as it is while it's being made, as a part of `step`. Nothing is said about code
/// that builds.
pub fn debug_within(project: &Project, step: Option<&Step>) -> Result<PathBuf, String> {
    let mut cargo = cargo(project, AppEnvironment::Development);
    ui::build(step, &mut cargo, &project.name).map(|built| built.program)
}

fn run(project: &Project, cargo: &mut Command) -> Result<PathBuf, String> {
    let step = Step::start(format!("Building {}", project.package.name));
    let built = ui::build(Some(&step), cargo, &project.name)?;
    step.done(&format!("Built {}", ui::shown(&built.program)));
    if !built.warnings.is_empty() {
        eprintln!("{}", built.warnings);
    }
    Ok(built.program)
}

/// `cargo build` in the project's folder.
pub fn cargo(project: &Project, environment: AppEnvironment) -> Command {
    let mut cargo = Command::new("cargo");
    cargo
        .arg("build")
        .current_dir(&project.root)
        .env(AppEnvironment::VARIABLE, environment.as_str());
    if environment == AppEnvironment::Development {
        cargo.env(DEVELOPMENT, "1");
    }
    cargo
}
