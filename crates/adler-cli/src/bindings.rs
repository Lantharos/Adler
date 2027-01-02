use std::{fs, path::Path, process::Command};

use crate::{build, dev::messages, project::Project, ui};

const VARIABLE: &str = "ADLER_BINDINGS";

pub fn run(project: &Project, check: bool) -> Result<(), String> {
    let path = project
        .bindings
        .as_deref()
        .ok_or("App.toml has no [bindings] with a path to write them to")?;
    let program = build::debug(project)?;
    let shown = ui::shown(path);
    if check {
        self::check(project, &program)?;
        ui::done(&format!("{shown} is up to date"));
    } else {
        write(project, &program)?;
        ui::done(&format!("Wrote {shown}"));
    }
    Ok(())
}

/// Has the app write the module, which it does instead of opening a window.
pub fn write(project: &Project, program: &Path) -> Result<(), String> {
    ask(&mut command(project, program, "write"))
}

/// Writes the module with the messages as they are now, which are newer than the program.
pub fn write_with_new_messages(project: &Project, program: &Path) -> Result<(), String> {
    let folder = project.development().join("bindings");
    fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    messages::write(project, &[], &folder)?;
    let interface = folder.join(build::APP).with_extension("js");
    ask(command(project, program, "write").env(build::INTERFACE, interface))
}

pub fn check(project: &Project, program: &Path) -> Result<(), String> {
    ask(&mut command(project, program, "check"))
}

fn command(project: &Project, program: &Path, what: &str) -> Command {
    let mut command = Command::new(program);
    command.current_dir(&project.root).env(VARIABLE, what);
    command
}

fn ask(app: &mut Command) -> Result<(), String> {
    let output = app
        .output()
        .map_err(|error| format!("couldn't start {}: {error}", app.get_program().display()))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(said.trim().trim_start_matches("Error: ").to_owned())
}
