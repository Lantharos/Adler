use std::{
    io::{ErrorKind, Write},
    process::{Command, Stdio},
    time::Instant,
};

use console::{Term, measure_text_width, style, truncate_str};

use super::LIVE;

/// One stage of a longer job. It says what it's busy with on a line of its own, and what it did
/// and how long that took once it's over.
pub struct Step {
    doing: String,
    started: Instant,
}

impl Step {
    pub fn start(doing: impl Into<String>) -> Self {
        let step = Self {
            doing: doing.into(),
            started: Instant::now(),
        };
        step.note("");
        step
    }

    /// What the step is busy with right now, such as the crate being compiled.
    pub fn note(&self, text: &str) {
        if !*LIVE {
            return;
        }
        let width = usize::from(Term::stderr().size().1);
        let left = width.saturating_sub(measure_text_width(&self.doing) + 5);
        let text = truncate_str(text, left, "…");
        eprint!(
            "\r\x1b[2K{} {}  {}",
            style("·").for_stderr().cyan(),
            self.doing,
            style(text).for_stderr().dim()
        );
        let _ = std::io::stderr().flush();
    }

    /// Ends the step with what it did.
    pub fn done(self, did: &str) {
        clear();
        super::took(did, self.started.elapsed());
    }
}

impl Drop for Step {
    fn drop(&mut self) {
        clear();
    }
}

fn clear() {
    if *LIVE {
        eprint!("\r\x1b[2K");
    }
}

/// Runs a tool that has to be installed, such as `rpmbuild`, and shows what it said only if it
/// fails.
pub fn tool(command: &mut Command) -> Result<(), String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let output = command
        .stdin(Stdio::null())
        .output()
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound => {
                format!("{name} isn't installed, and making this package needs it")
            }
            _ => format!("couldn't run {name}: {error}"),
        })?;
    if output.status.success() {
        return Ok(());
    }
    let said = [&output.stdout, &output.stderr]
        .map(|bytes| String::from_utf8_lossy(bytes).trim().to_owned())
        .join("\n");
    Err(format!("{name} failed\n{}", said.trim()))
}
