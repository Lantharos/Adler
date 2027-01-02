//! Writes the TypeScript module the interface calls the app through. Development builds do so
//! instead of opening a window when `ADLER_BINDINGS` is `write` or `check`.

mod docs;
mod messages;
mod module;

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::{Builder, Error, Result};

const VARIABLE: &str = "ADLER_BINDINGS";

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Wanted {
    Write,
    Check,
}

pub(crate) fn wanted() -> Option<Wanted> {
    match std::env::var(VARIABLE).ok()?.as_str() {
        "write" => Some(Wanted::Write),
        "check" => Some(Wanted::Check),
        _ => None,
    }
}

pub(crate) fn run(app: &Builder, wanted: Wanted) -> Result {
    let Some(path) = app.manifest.bindings.map(Path::new) else {
        return Ok(());
    };
    let module = module::render(app)?;
    let written = match fs::read_to_string(path) {
        Ok(written) => written,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(at(path, error)),
    };
    if written == module {
        return Ok(());
    }
    if wanted == Wanted::Check {
        return Err(format!(
            "{} is out of date. `adler bindings` writes it again",
            path.display()
        )
        .into());
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|error| at(folder, error))?;
    }
    fs::write(path, module).map_err(|error| at(path, error))
}

fn at(path: &Path, error: std::io::Error) -> Error {
    format!("{}: {error}", path.display()).into()
}
