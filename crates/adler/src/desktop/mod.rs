//! What the desktop does for the app beside its window. Each part starts the first time it is used.

mod files;
mod interface;
mod notifications;
mod print;
mod saved;
mod secrets;
mod session;
mod shortcuts;
mod sign_in;
mod tray;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::task::AbortHandle;
use tokio::time::timeout;

pub use files::{FileDialog, FileFilter};
pub(crate) use interface::answer;
pub use notifications::{Notification, Urgency};
pub use print::Print;
pub use saved::Saved;
pub use secrets::Secrets;
pub use session::{IdleWatch, PowerEvent, PowerSource, SleepBlocker};
pub use shortcuts::Shortcut;
pub use tray::{Tray, TrayItem};

use crate::App;
use notifications::Notifications;
use tray::ShownTray;

/// How long after a click its token can bring a window forward.
const FRESH: Duration = Duration::from_secs(10);
/// How long an app that ends waits for the desktop to take its last notification.
const LAST_WORDS: Duration = Duration::from_secs(1);

/// What a click, a key or a menu item does, on the app's own thread.
type Handler = Arc<dyn Fn(&App) + Send + Sync>;

/// The same for something that comes with a value, such as what was written in a reply.
type Hearer<T> = Arc<dyn Fn(&App, T) + Send + Sync>;

#[derive(Default)]
pub(crate) struct Desktop {
    /// The activation token of the last click outside the window.
    clicked: Mutex<Option<(String, Instant)>>,
    notifications: Notifications,
    tray: Mutex<Option<ShownTray>>,
    shortcuts: Mutex<Option<AbortHandle>>,
    power: Mutex<Option<session::PowerWatcher>>,
    pub(crate) saved: saved::Kept,
}

impl Desktop {
    /// The token that brings the window forward for what the person just clicked.
    pub(crate) fn take_token(&self) -> Option<String> {
        let (token, clicked) = self.clicked.lock().unwrap().take()?;
        (clicked.elapsed() < FRESH).then_some(token)
    }

    /// Waits for what the app still told the desktop before it ended.
    pub(crate) async fn finish(&self) {
        let _ = timeout(LAST_WORDS, self.notifications.sent()).await;
    }
}

impl App {
    /// Does something for a click outside the window, which [`present`](Self::present) can follow.
    fn clicked(&self, token: Option<String>, work: impl FnOnce(&App) + Send + 'static) {
        let app = self.clone();
        self.spawn(async move {
            *app.shared().desktop.clicked.lock().unwrap() =
                token.map(|token| (token, Instant::now()));
            work(&app);
        });
    }
}
