//! `adler new`: a small app to go on from, out of the files in `template`.

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use thermal_apps::valid_app_id;

use crate::{dev::bundler, ui};

macro_rules! files {
    ($folder:literal: $($path:literal),* $(,)?) => {
        &[$(($path, include_str!(concat!("../template/", $folder, "/", $path)))),*]
    };
}

type Files = &'static [(&'static str, &'static str)];

const SHARED: Files = files!("shared":
    "App.toml",
    "build.rs",
    "gitignore",
    "icon.svg",
    "tsconfig.json",
    "locales/en/app.ftl",
    "src/tasks.rs",
);
const KONTUR: Files = files!("kontur":
    "adler.config.ts",
    "package.json",
    "Cargo.toml",
    "app/commands.ts",
    "app/main.tsx",
    "src/main.rs",
);
const PLAIN: Files = files!("plain":
    "adler.config.ts",
    "package.json",
    "Cargo.toml",
    "app/commands.ts",
    "app/field.tsx",
    "app/scroll.tsx",
    "app/main.tsx",
    "src/main.rs",
);

/// What the app in the template is called, in each way it's written there.
const NAMES: [&str; 3] = ["org.example.Todo", "Todo", "\"todo\""];

pub fn run(folder: &Path, id: Option<&str>, plain: bool, install: bool) -> Result<(), String> {
    let name = Name::of(folder)?;
    let id = id.map_or_else(
        || format!("org.example.{}", name.title.replace(' ', "")),
        str::to_owned,
    );
    if !valid_app_id(&id) {
        return Err(format!(
            "{id} can't be an app's id. One looks like org.example.Notes"
        ));
    }
    let empty = fs::read_dir(folder).map_or(true, |mut entries| entries.next().is_none());
    if !empty {
        return Err(format!("{} has something in it already", folder.display()));
    }
    write(folder, &name, &id, plain)
        .map_err(|error| format!("couldn't write to {}: {error}", folder.display()))?;
    track(folder);
    ui::done(&format!("Made {}", folder.display()));
    if install {
        bundler::install(folder)?;
    }
    ui::hint(&format!("cd {} && adler dev", folder.display()));
    Ok(())
}

struct Name {
    /// As people read it: `My Notes`.
    title: String,
    /// As Cargo and Bun have it: `my-notes`.
    package: String,
}

impl Name {
    fn of(folder: &Path) -> Result<Self, String> {
        let folder = std::path::absolute(folder).map_err(|error| error.to_string())?;
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        let words: Vec<&str> = name
            .split(|character: char| !character.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        let first = words.first().and_then(|word| word.chars().next());
        if !name.is_ascii() || !first.is_some_and(|first| first.is_ascii_alphabetic()) {
            return Err(format!(
                "{name:?} can't name an app. Use letters and digits, starting with a letter"
            ));
        }
        Ok(Self {
            title: words
                .iter()
                .map(|word| capitalized(word))
                .collect::<Vec<_>>()
                .join(" "),
            package: words.join("-").to_lowercase(),
        })
    }
}

fn capitalized(word: &str) -> String {
    word[..1].to_uppercase() + &word[1..]
}

fn write(folder: &Path, name: &Name, id: &str, plain: bool) -> io::Result<()> {
    let quoted = format!("\"{}\"", name.package);
    for (path, text) in SHARED.iter().chain(if plain { PLAIN } else { KONTUR }) {
        let path: PathBuf = match *path {
            "gitignore" => folder.join(".gitignore"),
            path => folder.join(path),
        };
        fs::create_dir_all(path.parent().expect("files are in a folder"))?;
        let text = NAMES
            .iter()
            .zip([id, &name.title, &quoted])
            .fold((*text).to_owned(), |text, (old, new)| {
                text.replace(old, new)
            });
        fs::write(path, text)?;
    }
    Ok(())
}

/// Starts a Git repository, unless the app is made inside one.
fn track(folder: &Path) {
    let git = |arguments: &[&str]| {
        Command::new("git")
            .args(arguments)
            .current_dir(folder)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    if !git(&["rev-parse", "--is-inside-work-tree"]) {
        git(&["init"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(folder: &str) -> Option<(String, String)> {
        let name = Name::of(Path::new(folder)).ok()?;
        Some((name.title, name.package))
    }

    #[test]
    fn the_folder_names_the_app() {
        let named = |title: &str, package: &str| Some((title.to_owned(), package.to_owned()));
        assert_eq!(names("apps/notes"), named("Notes", "notes"));
        assert_eq!(names("my_great-App"), named("My Great App", "my-great-app"));
        assert_eq!(names("3d"), None);
        assert_eq!(names("Ärger"), None);
    }
}
