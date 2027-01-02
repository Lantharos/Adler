//! What `adler check` looks at, all of it at the same time.

mod messages;

use std::process::Command;

use thermal_package::icons;

use crate::{
    bindings, build,
    dev::bundler,
    project::Project,
    ui::{self, Step},
};

/// The folder with the app's messages, one folder in it for each language.
pub const MESSAGES: &str = "locales";

type Checked = Result<String, String>;

pub fn run(project: &Project) -> Result<(), String> {
    bundler::install(&project.root)?;
    let step = Step::start(format!("Checking {}", project.package.name));
    let results = std::thread::scope(|scope| {
        [
            scope.spawn(|| code(project)),
            scope.spawn(|| interface(project)),
            scope.spawn(|| messages(project)),
            scope.spawn(|| icon(project)),
        ]
        .map(|check| check.join().expect("a check never panics"))
    });
    drop(step);
    let mut wrong = 0;
    for result in results {
        match result {
            Ok(fine) => ui::done(&fine),
            Err(message) => {
                ui::error(&message);
                wrong += 1;
            }
        }
    }
    match wrong {
        0 => Ok(()),
        1 => Err("one check failed".to_owned()),
        _ => Err(format!("{wrong} checks failed")),
    }
}

/// Builds the app, whose build script reads App.toml, and compares its bindings.
fn code(project: &Project) -> Checked {
    let program = build::debug_within(project, None)?;
    if project.bindings.is_none() {
        return Ok("App.toml and the Rust side".to_owned());
    }
    bindings::check(project, &program)?;
    Ok("App.toml, the Rust side and its bindings".to_owned())
}

/// Bundles the interface, which finds unknown classes and icons, and checks its types.
fn interface(project: &Project) -> Checked {
    std::thread::scope(|scope| {
        let types = scope.spawn(|| types(project));
        let problems = bundler::problems(project)?;
        types.join().expect("a check never panics")?;
        if problems.is_empty() {
            Ok("The interface".to_owned())
        } else {
            Err(format!(
                "the interface has mistakes\n{}",
                problems.join("\n")
            ))
        }
    })
}

fn types(project: &Project) -> Result<(), String> {
    if !project.root.join("tsconfig.json").is_file() {
        return Err("there's no tsconfig.json to check the interface's types with".to_owned());
    }
    let output = Command::new("bun")
        .args(["x", "tsc", "--noEmit", "--pretty", "-p", "."])
        .current_dir(&project.root)
        .output()
        .map_err(|error| format!("couldn't run bun: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "the interface's types don't fit\n{}",
            String::from_utf8_lossy(&output.stdout).trim()
        ))
    }
}

pub fn messages(project: &Project) -> Checked {
    messages::check(&project.root)
}

fn icon(project: &Project) -> Checked {
    let Some(icon) = &project.package.icon else {
        return Err("App.toml names no icon".to_owned());
    };
    icons::load(icon)?;
    Ok("The icon".to_owned())
}
