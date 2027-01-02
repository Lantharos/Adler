use std::{
    io::{BufRead, BufReader, Read},
    path::PathBuf,
    process::{Command, Stdio},
    sync::Mutex,
};

use serde_json::Value;

use super::Step;
use crate::process::with_us;

/// The words Cargo starts its status lines with. Everything else it writes is about the code.
const STATUS: [&str; 12] = [
    "Adding",
    "Blocking",
    "Building",
    "Compiling",
    "Downloaded",
    "Downloading",
    "Finished",
    "Fresh",
    "Locking",
    "Updating",
    "Unpacking",
    "Removing",
];
/// What Cargo says before what a build script wrote.
const SCRIPT_FAILED: &str = "--- stderr";
/// Lines with more bytes than this are commands, such as the linker's with every library in it.
const READABLE: usize = 2000;

pub struct Built {
    pub program: PathBuf,
    /// What the compiler had to say about code that builds.
    pub warnings: String,
}

/// Runs a `cargo build` as part of `step` and answers the program `name` it built, or what the
/// compiler said.
pub fn build(step: Option<&Step>, command: &mut Command, name: &str) -> Result<Built, String> {
    let mut child = with_us(command)
        .arg("--message-format=json-render-diagnostics")
        .env("CARGO_TERM_PROGRESS_WHEN", "never")
        .env(
            "CARGO_TERM_COLOR",
            if *super::LIVE { "always" } else { "never" },
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("couldn't run cargo: {error}"))?;
    let said = Mutex::new(String::new());
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let program = std::thread::scope(|scope| {
        scope.spawn(|| follow(step, err.expect("stderr is piped"), &said));
        BufReader::new(out.expect("stdout is piped"))
            .lines()
            .map_while(Result::ok)
            .filter_map(|line| program(&line, name))
            .last()
    });
    let status = child.wait().map_err(|error| error.to_string())?;
    let said = said.into_inner().expect("the reader has finished");
    let said = said.trim_matches('\n');
    if !status.success() {
        return Err(script_error(said).unwrap_or(said).to_owned());
    }
    Ok(Built {
        program: program.ok_or_else(|| format!("cargo built no program called {name}"))?,
        warnings: said.to_owned(),
    })
}

fn follow(step: Option<&Step>, source: impl Read, said: &Mutex<String>) {
    for line in BufReader::new(source).lines().map_while(Result::ok) {
        let plain = console::strip_ansi_codes(&line);
        let plain = plain.trim();
        if plain
            .split(' ')
            .next()
            .is_some_and(|word| STATUS.contains(&word))
        {
            if let Some(step) = step {
                step.note(plain);
            }
            continue;
        }
        if line.len() > READABLE {
            continue;
        }
        let mut said = said.lock().expect("only this thread writes");
        said.push_str(&line);
        said.push('\n');
    }
}

/// The path of the program `name`, when `line` is Cargo's message that it's built.
fn program(line: &str, name: &str) -> Option<PathBuf> {
    let message: Value = serde_json::from_str(line).ok()?;
    (message["reason"] == "compiler-artifact" && message["target"]["name"] == name)
        .then(|| message["executable"].as_str().map(PathBuf::from))?
}

/// What the app's build script wrote when it's what failed, without Cargo's words around it.
fn script_error(said: &str) -> Option<&str> {
    if !said.contains("failed to run custom build command") {
        return None;
    }
    let (_, written) = said.split_once(SCRIPT_FAILED)?;
    Some(written.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_build_script_speaks_for_itself() {
        let said = "error: failed to run custom build command for `notes v0.1.0 (/notes)`\n\nCaused by:\n  process didn't exit successfully: `/notes/target/debug/build/notes-1/build-script-build` (exit status: 1)\n  --- stdout\n  cargo:rerun-if-changed=app\n\n  --- stderr\n  app/main.tsx:4:9: Expected \">\"";
        assert_eq!(script_error(said), Some("app/main.tsx:4:9: Expected \">\""));
        assert_eq!(script_error("error[E0425]: cannot find value `x`"), None);
    }
}
