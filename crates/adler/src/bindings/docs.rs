use std::fs;
use std::panic::Location;
use std::path::{Path, PathBuf};

/// Reads the documentation above the static that made a topic or event, which a const can't carry
/// itself. `near` is a folder of the app, for the paths that Cargo gives from its workspace.
pub(super) fn above(place: &Location<'_>, near: &Path) -> Vec<String> {
    let Some(source) =
        find(Path::new(place.file()), near).and_then(|path| fs::read_to_string(path).ok())
    else {
        return Vec::new();
    };
    let lines: Vec<&str> = source.lines().take(place.line() as usize).collect();
    let Some(item) = lines.iter().rposition(|line| {
        line.split_whitespace()
            .any(|word| matches!(word, "static" | "const"))
    }) else {
        return Vec::new();
    };
    let mut docs: Vec<String> = lines[..item]
        .iter()
        .rev()
        .map(|line| line.trim())
        .take_while(|line| line.starts_with("///") || line.starts_with("#["))
        .filter_map(|line| line.strip_prefix("///"))
        .map(|line| line.trim().to_owned())
        .collect();
    docs.reverse();
    docs
}

fn find(file: &Path, near: &Path) -> Option<PathBuf> {
    near.ancestors()
        .map(|folder| folder.join(file))
        .find(|path| path.is_file())
}

/// Writes documentation as a comment for TypeScript.
pub(super) fn comment(docs: &[impl AsRef<str>]) -> String {
    let lines: Vec<String> = docs
        .iter()
        .map(|line| line.as_ref().replace("*/", "*\\/"))
        .collect();
    match &lines[..] {
        [] => String::new(),
        [line] => format!("/** {line} */\n"),
        lines => {
            let body: String = lines
                .iter()
                .map(|line| format!(" * {line}").trim_end().to_owned() + "\n")
                .collect();
            format!("/**\n{body} */\n")
        }
    }
}
