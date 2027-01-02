use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub(super) use thermal_desktop::PowerWatcher;
use thermal_desktop::{IdleState, RecentDocuments};
pub use thermal_desktop::{IdleWatch, PowerEvent, PowerSource, SleepBlocker};

use crate::{App, Result};

impl App {
    /// Keeps the computer from sleeping until the returned value is dropped. The screen can still
    /// turn off. `reason` is what the desktop may tell the person.
    pub async fn keep_awake(&self, reason: &str) -> Result<SleepBlocker> {
        Ok(SleepBlocker::system(reason).await?)
    }

    /// Keeps the screen on, and so the computer awake, until the returned value is dropped.
    pub async fn keep_screen_on(&self, reason: &str) -> Result<SleepBlocker> {
        Ok(SleepBlocker::display(reason).await?)
    }

    /// Hears when nobody used the computer for `after`, with `true`, and when somebody does again,
    /// until the returned value is dropped.
    pub async fn on_idle(
        &self,
        after: Duration,
        work: impl Fn(&App, bool) + Send + Sync + 'static,
    ) -> Result<IdleWatch> {
        let (app, work) = (self.clone(), Arc::new(work));
        let hear = Arc::new(move |state| {
            let (here, work) = (app.clone(), work.clone());
            app.spawn(async move { work(&here, state == IdleState::Idle) });
        });
        Ok(IdleWatch::start(after, hear).await?)
    }

    /// Hears when the computer sleeps or wakes, the screen locks or unlocks, and the battery or its
    /// charger change, for as long as the app runs. Fails where the app can't be told, which is so in
    /// Schelf's sandbox.
    pub async fn on_power(&self, work: impl FnMut(&App, PowerEvent) + Send + 'static) -> Result {
        let (app, work) = (self.clone(), Arc::new(Mutex::new(work)));
        let hear = Arc::new(move |event| {
            let (here, work) = (app.clone(), work.clone());
            app.spawn(async move { work.lock().unwrap()(&here, event) });
        });
        let watcher = PowerWatcher::connect(hear).await?;
        *self.shared().desktop.power.lock().unwrap() = Some(watcher);
        Ok(())
    }

    /// Adds a file to the desktop's recent ones. What the person chose in a dialog is there already.
    pub async fn add_recent(&self, file: impl AsRef<Path>) -> Result {
        let (name, file) = (self.shared().title.clone(), file.as_ref().to_owned());
        crate::blocking(move || {
            let program = std::env::current_exe()?;
            Ok(RecentDocuments::new(&name, &program).add(&file)?)
        })
        .await
    }
}
