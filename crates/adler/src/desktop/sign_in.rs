use thermal_desktop::autostart::{self, Autostart};
use thermal_desktop::{AutostartEntry, entry, sandboxed};

use crate::{App, Result, Saved};

/// What the desktop answered a sandboxed app last, as it has no way to ask again.
static STARTS: Saved<bool> = Saved::new("starts-at-sign-in");

impl App {
    /// Whether the app starts when the person signs in. In a sandbox this is what the desktop last
    /// allowed.
    pub fn starts_at_sign_in(&self) -> bool {
        match sandboxed() {
            true => self.saved(&STARTS),
            false => autostart::state(self.id()).is_ok_and(|state| state == Autostart::On),
        }
    }

    /// Starts the app when the person signs in, or stops doing so. It then gets the
    /// `autostart_arguments` in `App.toml`, such as `--background`. Answers whether it starts from now
    /// on, which the desktop can refuse an app in a sandbox.
    pub async fn start_at_sign_in(&self, start: bool) -> Result<bool> {
        let program = std::env::var_os("APPIMAGE")
            .map_or_else(std::env::current_exe, |image| Ok(image.into()))?;
        let program = program
            .to_str()
            .ok_or("the app's path has characters that can't be written")?;
        let command: Vec<&str> = std::iter::once(program)
            .chain(self.shared().sign_in_arguments.iter().copied())
            .collect();
        if !sandboxed() {
            autostart::write(&AutostartEntry {
                id: self.id().to_owned(),
                name: self.shared().title.clone(),
                command: entry::command_line(command),
                enabled: start,
            })?;
            return Ok(start);
        }
        let reason = format!("{} starts when you sign in", self.shared().title);
        let starts = autostart::request(&self.portal_parent(), start, &command, &reason).await?;
        self.change(&STARTS, |known| *known = starts);
        Ok(starts)
    }
}
