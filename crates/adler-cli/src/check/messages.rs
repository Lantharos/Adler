use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use fluent_syntax::{ast, parser};

const ORIGINAL: &str = "en";

/// The messages of a language, and what is wrong in its files.
#[derive(Default)]
struct Language {
    messages: BTreeMap<String, String>,
    problems: Vec<String>,
}

/// Reads every language's messages and compares them with the English ones.
pub fn check(root: &Path) -> Result<String, String> {
    let folder = root.join(super::MESSAGES);
    let mut languages = BTreeMap::new();
    for path in listed(&folder) {
        if path.is_dir() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            languages.insert(name.into_owned(), Language::read(root, &path));
        }
    }
    let original: BTreeSet<String> = languages
        .get(ORIGINAL)
        .map(|english| english.messages.keys().cloned().collect())
        .unwrap_or_default();
    let mut problems = Vec::new();
    let mut missing = Vec::new();
    for (name, language) in &mut languages {
        problems.append(&mut language.problems);
        for (id, place) in &language.messages {
            if !original.contains(id) {
                problems.push(format!("{place}: no English message is called {id}"));
            }
        }
        let left = original
            .iter()
            .filter(|id| !language.messages.contains_key(*id))
            .count();
        if left > 0 {
            missing.push(format!("{left} left in {name}"));
        }
    }
    if !problems.is_empty() {
        return Err(format!(
            "the messages have mistakes\n{}",
            problems.join("\n")
        ));
    }
    let said = match languages.len() {
        0 => "No messages to translate".to_owned(),
        1 => format!("{} messages", original.len()),
        count => format!("{} messages in {count} languages", original.len()),
    };
    Ok(if missing.is_empty() {
        said
    } else {
        format!("{said}, {}", missing.join(", "))
    })
}

impl Language {
    fn read(root: &Path, folder: &Path) -> Self {
        let mut language = Self::default();
        for path in listed(folder) {
            if path.extension().is_some_and(|extension| extension == "ftl") {
                let shown = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .display()
                    .to_string();
                match fs::read_to_string(&path) {
                    Ok(text) => language.add(&shown, &text),
                    Err(error) => language.problems.push(format!("{shown}: {error}")),
                }
            }
        }
        language
    }

    fn add(&mut self, file: &str, text: &str) {
        let resource = match parser::parse_runtime(text) {
            Ok(resource) => resource,
            Err((resource, errors)) => {
                for error in errors {
                    let line = line_of(text, error.pos.start);
                    self.problems.push(format!("{file}:{line}: {}", error.kind));
                }
                resource
            }
        };
        for entry in &resource.body {
            let ast::Entry::Message(message) = entry else {
                continue;
            };
            let at = message.id.name.as_ptr() as usize - text.as_ptr() as usize;
            let place = format!("{file}:{}", line_of(text, at));
            self.messages.insert(message.id.name.to_owned(), place);
        }
    }
}

fn line_of(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count() + 1
}

fn listed(folder: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = folder.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        folder
    }

    #[test]
    fn counts_what_is_left_to_translate() {
        let folder = project(&[
            ("locales/en/app.ftl", "add = Add\nremove = Remove\n"),
            ("locales/sq/app.ftl", "add = Shto\n"),
        ]);
        assert_eq!(
            check(folder.path()).unwrap(),
            "2 messages in 2 languages, 1 left in sq"
        );
    }

    #[test]
    fn a_mistake_names_its_file_and_line() {
        let folder = project(&[
            ("locales/en/app.ftl", "add = Add\n"),
            (
                "locales/de/app.ftl",
                "add = Hinzufügen\nad = Zu\n\nbroken = { $\n",
            ),
        ]);
        let said = check(folder.path()).unwrap_err();
        assert!(
            said.contains("locales/de/app.ftl:2: no English message is called ad"),
            "{said}"
        );
        assert!(said.contains("locales/de/app.ftl:4: "), "{said}");
    }
}
