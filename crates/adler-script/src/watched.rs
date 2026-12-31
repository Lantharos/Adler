use std::cell::OnceCell;
use std::io;

use adler_apps::{AppChanges, AppWatch};

/// Notices apps coming and going from the first time the script asks about one.
#[derive(Default)]
pub(crate) struct Watched(OnceCell<Option<AppWatch>>);

impl Watched {
    pub fn start(&self) {
        self.0.get_or_init(|| {
            AppWatch::new()
                .inspect_err(|error| eprintln!("adler: can't notice new apps: {error}"))
                .ok()
        });
    }

    pub fn get(&self) -> Option<&AppWatch> {
        self.0.get()?.as_ref()
    }

    pub fn drain(&mut self, changes: &mut AppChanges) -> io::Result<()> {
        match self.0.get_mut() {
            Some(Some(watch)) => watch.drain(changes),
            _ => Ok(()),
        }
    }
}
