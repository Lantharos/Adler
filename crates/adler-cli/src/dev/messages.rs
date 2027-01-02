//! The messages a running app reads, put together the way its build does.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use crate::{build, project::Project};

/// Writes a file for each language the app speaks to `out`, with the messages of libraries first.
pub fn write(project: &Project, libraries: &[PathBuf], out: &Path) -> Result<(), String> {
    let own = project.root.join(crate::check::MESSAGES);
    let mut languages = BTreeMap::from([("en".to_owned(), String::new())]);
    for folder in listed(&own).filter(|path| path.is_dir()) {
        languages.insert(name(&folder), String::new());
    }
    for (language, source) in &mut languages {
        for folder in libraries.iter().chain([&own]) {
            for file in listed(&folder.join(language)) {
                if file.extension().is_some_and(|extension| extension == "ftl") {
                    source.push_str(&read(&file)?);
                    source.push('\n');
                }
            }
        }
        place(&out.join(format!("{}.{language}.ftl", build::APP)), source)?;
    }
    Ok(())
}

fn listed(folder: &Path) -> impl Iterator<Item = PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    paths.into_iter()
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// Puts a file in place at once, so the app never reads half of it.
fn place(path: &Path, contents: &str) -> Result<(), String> {
    let new = path.with_extension("new");
    fs::write(&new, contents)
        .and_then(|()| fs::rename(&new, path))
        .map_err(|error| format!("{}: {error}", path.display()))
}
