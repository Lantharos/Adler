use std::{path::Path, process::Command};

use console::style;

use crate::{
    project::{Project, Updates},
    ui,
};

const TOOLS: [(&str, &str, &str); 5] = [
    ("Rust", "rustc", ""),
    ("Bun", "bun", ""),
    ("deb", "dpkg-deb", "needed by adler bundle --target deb"),
    ("rpm", "rpmbuild", "needed by adler bundle --target rpm"),
    ("archive", "tar", "needed by adler bundle --target tar"),
];

pub fn run(folder: &Path) -> Result<(), String> {
    match Project::find(folder) {
        Ok(project) => describe(&project),
        Err(problem) => ui::hint(&problem),
    }
    row("Adler", env!("CARGO_PKG_VERSION"));
    for (name, program, purpose) in TOOLS {
        match version(program) {
            Some(version) => row(name, &version),
            None if purpose.is_empty() => row(name, "not installed"),
            None => row(name, &format!("{program} isn't installed, {purpose}")),
        }
    }
    row("Runs on", &system());
    Ok(())
}

fn describe(project: &Project) {
    let package = &project.package;
    println!("{}", style(&package.name).bold());
    row("Id", &package.id);
    row("Version", &package.version);
    row("Folder", &project.root.display().to_string());
    row("Interface", &relative(&project.entry, &project.root));
    row(
        "AppImage",
        &match &project.updates {
            Some(Updates::Github { owner, repository }) => {
                format!("follows the releases of {owner}/{repository}")
            }
            Some(Updates::Zsync { url }) => format!("follows {url}"),
            None => "updated by Schelf, where Schelf installed it".to_owned(),
        },
    );
    println!();
}

fn relative(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

fn row(label: &str, value: &str) {
    println!("{} {value}", style(format!("{label:<10}")).dim());
}

/// The version a program answers with, without its name.
fn version(program: &str) -> Option<String> {
    let output = Command::new(program).arg("--version").output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let line = text.lines().next()?;
    line.split_whitespace()
        .find(|word| word.starts_with(|first: char| first.is_ascii_digit()))
        .map(str::to_owned)
}

fn system() -> String {
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = release
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))
        .map_or("Linux", |name| name.trim_matches('"'));
    format!("{name}, {}", std::env::consts::ARCH)
}
