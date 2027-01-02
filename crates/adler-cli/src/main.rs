//! The `adler` command.

mod bindings;
mod build;
mod bundle;
mod check;
mod cli;
mod dev;
mod icon;
mod info;
mod install;
mod new;
mod process;
mod project;
mod ui;

use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::Parser;

use cli::{Cli, Command};
use project::Project;

fn main() -> ExitCode {
    end_with_the_reader();
    match run(Cli::parse().command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            ui::error(&message);
            ExitCode::FAILURE
        }
    }
}

/// Ends quietly when whoever reads the output stops, as `head` does.
fn end_with_the_reader() {
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
}

fn run(command: Command) -> Result<(), String> {
    match command {
        Command::New {
            folder,
            id,
            plain,
            no_install,
        } => new::run(&folder, id.as_deref(), plain, !no_install),
        Command::Dev { project, args } => dev::run(Project::find(&project)?, &args),
        Command::Check { project } => check::run(&Project::find(&project)?),
        Command::Bindings { project, check } => bindings::run(&Project::find(&project)?, check),
        Command::Build { project } => build::release(&Project::find(&project)?).map(|_| ()),
        Command::Bundle {
            project,
            targets,
            out,
            json,
        } => bundle::run(&Project::find(&project)?, &targets, out.as_deref(), json),
        Command::Install { project } => install::install(&Project::find(&project)?),
        Command::Uninstall { app } => install::uninstall(&app),
        Command::Icon {
            image,
            out,
            project,
        } => icon::run(&Project::find(&project)?, image.as_deref(), &out),
        Command::Info { project } => info::run(&project),
    }
}

/// Where the command keeps what it fetched.
fn cache() -> Result<PathBuf, String> {
    home("XDG_CACHE_HOME", ".cache").map(|folder| folder.join("adler"))
}

/// One of the person's folders: where `variable` says, or `usual` in their home.
fn home(variable: &str, usual: &str) -> Result<PathBuf, String> {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(Path::new(usual))))
        .ok_or_else(|| "there's no home folder to keep files in".to_owned())
}
