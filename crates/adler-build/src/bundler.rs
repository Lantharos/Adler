use std::collections::BTreeMap;
use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::manifest::Known;
use crate::{Error, development, watch};

/// Leave the interface out when they are set: `adler dev` bundles it itself and has the app load it
/// from there, and an app that only writes its bindings shows none.
const WITHOUT_INTERFACE: [&str; 2] = ["ADLER_DEV", "ADLER_BINDINGS"];

const BUNDLER: &str = "await import('@lantharos/adler/build')";

#[derive(Serialize)]
struct Order<'a> {
    version: &'a str,
    root: &'a Path,
    outdir: &'a Path,
    entries: BTreeMap<&'a str, &'a Path>,
    development: bool,
}

#[derive(Deserialize)]
struct Report {
    problems: Vec<String>,
    inputs: Vec<PathBuf>,
    messages: Vec<PathBuf>,
}

/// Bundles the interfaces and compiles them. Gives the folders with the messages of plugins.
pub(crate) fn bundle(
    root: &Path,
    out: &Path,
    apps: &[(String, Known)],
) -> Result<Vec<PathBuf>, Error> {
    for variable in WITHOUT_INTERFACE {
        println!("cargo::rerun-if-env-changed={variable}");
    }
    let without = WITHOUT_INTERFACE
        .iter()
        .any(|variable| env::var_os(variable).is_some());
    let order = Order {
        version: env!("CARGO_PKG_VERSION"),
        root,
        outdir: out,
        entries: match without {
            true => BTreeMap::new(),
            false => apps
                .iter()
                .map(|(name, app)| (name.as_str(), app.entry.as_path()))
                .collect(),
        },
        development: development(),
    };
    let report = run(root, &order)?;
    if !report.problems.is_empty() {
        return Err(report.problems.join("\n").into());
    }
    for input in &report.inputs {
        watch(input);
    }
    for (name, _) in apps {
        if without {
            for file in ["js", "code"] {
                std::fs::write(out.join(name).with_extension(file), "")?;
            }
        } else {
            adler_engine::compile(out, name);
        }
    }
    Ok(report.messages)
}

fn run(root: &Path, order: &Order) -> Result<Report, Error> {
    let output = Command::new("bun")
        .args(["-e", BUNDLER, &serde_json::to_string(order)?])
        .current_dir(root)
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| {
            format!(
                "the interface is built with Bun, which doesn't start: {error}. See https://bun.sh"
            )
        })?;
    let printed = String::from_utf8_lossy(&output.stdout);
    let report = printed
        .lines()
        .last()
        .and_then(|line| serde_json::from_str(line).ok());
    report.ok_or_else(|| {
        let error = String::from_utf8_lossy(&output.stderr);
        if error.contains("@lantharos/adler/build") {
            format!(
                "@lantharos/adler isn't installed. Run `bun install` in {}",
                root.display()
            )
            .into()
        } else {
            format!("the interface failed to build\n{}", error.trim()).into()
        }
    })
}
