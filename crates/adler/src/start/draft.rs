//! Reads the messages from files while someone works on the app, in development builds only.
//! `app.en.ftl` and the like are beside the script that `ADLER_INTERFACE` names.

use std::fs;
use std::io;
use std::mem::MaybeUninit;
use std::path::{Path, PathBuf};

use rustix::fs::inotify::{self, CreateFlags, WatchFlags};

use super::{Language, MESSAGES};
use crate::App;
use crate::app::json;

const VARIABLE: &str = "ADLER_INTERFACE";
const SOURCE: &str = "en";

/// The messages in the files, the English ones first, if there are any.
pub(super) fn languages() -> Option<&'static [Language]> {
    let script = PathBuf::from(std::env::var_os(VARIABLE)?);
    let name = script.file_stem()?.to_str()?;
    let mut languages: Vec<Language> = fs::read_dir(script.parent()?)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let file = entry.file_name().into_string().ok()?;
            let tag = file
                .strip_prefix(name)?
                .strip_prefix('.')?
                .strip_suffix(".ftl")?;
            Some(Language {
                tag: kept(tag.to_owned()),
                source: kept(fs::read_to_string(entry.path()).ok()?),
            })
        })
        .collect();
    languages.sort_by_key(|language| (language.tag != SOURCE, language.tag));
    (!languages.is_empty()).then(|| &*languages.leak())
}

fn kept(text: String) -> &'static str {
    text.leak()
}

/// Shows the messages again whenever a file with them is put in place.
pub(super) fn follow(app: App) {
    let Some(script) = std::env::var_os(VARIABLE).map(PathBuf::from) else {
        return;
    };
    std::thread::spawn(move || {
        if let Some(folder) = script.parent()
            && let Err(error) = watch(&app, folder)
        {
            eprintln!("adler: the messages aren't followed: {error}");
        }
    });
}

fn watch(app: &App, folder: &Path) -> io::Result<()> {
    let changes = inotify::init(CreateFlags::CLOEXEC)?;
    inotify::add_watch(&changes, folder, WatchFlags::MOVED_TO | WatchFlags::DELETE)?;
    let mut buffer = [MaybeUninit::uninit(); 4096];
    let mut reader = inotify::Reader::new(&changes, &mut buffer);
    loop {
        let event = reader.next()?;
        let changed = event
            .file_name()
            .is_some_and(|name| name.to_bytes().ends_with(b".ftl"));
        if changed && let Some(languages) = languages() {
            let messages = app.shared().languages.replace(languages);
            app.send_json(MESSAGES, json(&messages));
        }
    }
}
