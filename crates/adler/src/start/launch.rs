use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// What the app was opened with.
#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
pub struct Launch {
    /// Everything after the program's name.
    pub arguments: Vec<String>,
    /// Every argument that isn't an option or a link, as the full path of a file to open.
    pub files: Vec<PathBuf>,
    /// The links to open, such as `https://…` or `notes:…`.
    pub links: Vec<String>,
    /// The folder it was opened from.
    pub folder: PathBuf,
    /// The activation token of what the person clicked. Adler brings the window forward with it.
    #[serde(skip)]
    pub token: Option<String>,
}

impl Launch {
    /// How this process was started.
    pub fn of_process() -> Self {
        Self::new(
            std::env::args_os().skip(1),
            std::env::current_dir().unwrap_or_default(),
            std::env::var("XDG_ACTIVATION_TOKEN")
                .ok()
                .filter(|token| !token.is_empty()),
        )
    }

    pub fn new(
        arguments: impl IntoIterator<Item = OsString>,
        folder: PathBuf,
        token: Option<String>,
    ) -> Self {
        let mut launch = Self {
            folder,
            token,
            ..Self::default()
        };
        let mut options = true;
        for argument in arguments {
            let text = argument.to_string_lossy().into_owned();
            launch.arguments.push(text.clone());
            if options && text == "--" {
                options = false;
            } else if let Some(path) = text.strip_prefix("file://") {
                launch.files.push(from_uri(path));
            } else if is_link(&text) {
                launch.links.push(text);
            } else if !options || !text.starts_with('-') {
                launch.files.push(launch.folder.join(argument));
            }
        }
        launch
    }
}

fn is_link(text: &str) -> bool {
    text.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme.starts_with(|first: char| first.is_ascii_alphabetic())
            && scheme
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"+-.".contains(&byte))
    })
}

fn from_uri(rest: &str) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    let path = &rest[rest.find('/').unwrap_or(0)..];
    let mut bytes = Vec::with_capacity(path.len());
    let mut left = path.as_bytes();
    while let Some((&byte, after)) = left.split_first() {
        let escaped = (byte == b'%')
            .then(|| after.get(..2))
            .flatten()
            .and_then(|digits| u8::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok());
        left = match escaped {
            Some(_) => &after[2..],
            None => after,
        };
        bytes.push(escaped.unwrap_or(byte));
    }
    OsString::from_vec(bytes).into()
}

/// The `file://` address of a full path.
pub(crate) fn file_uri(path: impl AsRef<Path>) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut uri = String::from("file://");
    for &byte in path.as_ref().as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_told_apart() {
        let launch = Launch::new(
            [
                "--new",
                "notes.txt",
                "/tmp/a b",
                "file:///tmp/c%20d",
                "https://luft.computer",
                "--",
                "-odd-name",
            ]
            .map(OsString::from),
            "/home/ada".into(),
            None,
        );
        assert_eq!(launch.arguments.len(), 7);
        assert_eq!(launch.links, ["https://luft.computer"]);
        assert_eq!(
            launch.files,
            [
                "/home/ada/notes.txt",
                "/tmp/a b",
                "/tmp/c d",
                "/home/ada/-odd-name"
            ]
            .map(PathBuf::from)
        );
    }

    #[test]
    fn file_addresses_survive_the_round_trip() {
        let path = "/tmp/100% & ünï/a b.txt";
        assert_eq!(
            from_uri(file_uri(path).strip_prefix("file://").unwrap()),
            Path::new(path)
        );
    }
}
