//! Adler's bundler, which runs in Bun and builds the interface again by itself as it changes.

use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::Sender,
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::Event;
use crate::{
    build,
    process::with_us,
    project::Project,
    ui::{self, Step},
};

const SCRIPT: &str = "await import('@lantharos/adler/build')";

#[derive(Serialize)]
struct Order<'a> {
    version: &'a str,
    root: &'a Path,
    outdir: &'a Path,
    entries: BTreeMap<&'a str, &'a Path>,
    development: bool,
    watch: bool,
}

/// What came of bundling once.
#[derive(Deserialize)]
pub struct Bundled {
    /// What is wrong, each with its place.
    pub problems: Vec<String>,
    /// The folders with the messages of libraries.
    pub messages: Vec<PathBuf>,
    /// How many milliseconds passed since the change that led to it.
    took: f64,
}

impl Bundled {
    pub fn took(&self) -> Duration {
        Duration::from_secs_f64(self.took / 1000.0)
    }
}

pub struct Bundler(Child);

impl Bundler {
    pub(super) fn start(project: &Project, sender: Sender<Event>) -> Result<Self, String> {
        let mut child = with_us(&mut command(project, true)?)
            .stdin(Stdio::null())
            .spawn()
            .map_err(no_bun)?;
        let reports = BufReader::new(child.stdout.take().expect("stdout is piped"));
        thread::spawn(move || {
            for line in reports.lines().map_while(Result::ok) {
                match serde_json::from_str(&line) {
                    Ok(bundled) => {
                        let _ = sender.send(Event::Bundled(bundled));
                    }
                    Err(_) => eprintln!("{line}"),
                }
            }
            let _ = sender.send(Event::BundlerStopped);
        });
        Ok(Self(child))
    }
}

impl Drop for Bundler {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn command(project: &Project, watch: bool) -> Result<Command, String> {
    let folder = project.development();
    std::fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let order = Order {
        version: env!("CARGO_PKG_VERSION"),
        root: &project.root,
        outdir: &folder,
        entries: BTreeMap::from([(build::APP, project.entry.as_path())]),
        development: true,
        watch,
    };
    let mut bun = Command::new("bun");
    bun.args(["-e", SCRIPT])
        .arg(serde_json::to_string(&order).expect("paths are text"))
        .current_dir(&project.root)
        .stdout(Stdio::piped());
    Ok(bun)
}

/// Bundles once, to find what is wrong.
pub fn problems(project: &Project) -> Result<Vec<String>, String> {
    let output = command(project, false)?
        .stderr(Stdio::piped())
        .output()
        .map_err(no_bun)?;
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .last()
        .and_then(|line| serde_json::from_str::<Bundled>(line).ok())
        .map(|bundled| bundled.problems)
        .ok_or_else(|| String::from_utf8_lossy(&output.stderr).trim().to_owned())
}

/// Gets the project's packages when they aren't there.
pub fn install(root: &Path) -> Result<(), String> {
    if root.join("node_modules/@lantharos/adler").exists() {
        return Ok(());
    }
    let step = Step::start("Getting the interface's packages");
    ui::tool(Command::new("bun").arg("install").current_dir(root))?;
    step.done("Got the interface's packages");
    Ok(())
}

fn no_bun(error: std::io::Error) -> String {
    format!("Bun builds the interface and doesn't start: {error}. See https://bun.sh")
}
