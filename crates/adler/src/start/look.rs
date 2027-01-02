//! Follows how the person wants things to look, through the settings portal.

use std::collections::HashMap;

use adler_shell::Ask;
use futures_util::StreamExt;
use serde::Serialize;
use tokio::sync::oneshot;
use zbus::OwnedVariant;

use crate::App;

const LOOK: &str = "adler.look";
const APPEARANCE: &str = "org.freedesktop.appearance";
const INTERFACE: &str = "org.gnome.desktop.interface";

#[zbus::proxy(
    interface = "org.freedesktop.portal.Settings",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop"
)]
trait Settings {
    fn read_all(
        &self,
        namespaces: &[&str],
    ) -> zbus::Result<HashMap<String, HashMap<String, OwnedVariant>>>;

    #[zbus(signal)]
    fn setting_changed(&self, namespace: &str, key: &str, value: OwnedVariant) -> zbus::Result<()>;
}

#[derive(Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Look {
    scheme: &'static str,
    contrast: bool,
    text_scale: f64,
    #[serde(skip)]
    less_motion: bool,
}

impl Look {
    const ORDINARY: Self = Self {
        scheme: "light",
        contrast: false,
        text_scale: 1.0,
        less_motion: false,
    };

    fn read(&mut self, namespace: &str, key: &str, value: &OwnedVariant) {
        let number = || u32::try_from(value).unwrap_or_default();
        match (namespace, key) {
            (APPEARANCE, "color-scheme") => {
                self.scheme = if number() == 1 { "dark" } else { "light" }
            }
            (APPEARANCE, "contrast") => self.contrast = number() == 1,
            (APPEARANCE, "reduced-motion") => self.less_motion = number() == 1,
            (INTERFACE, "text-scaling-factor") => {
                self.text_scale = f64::try_from(value).unwrap_or(1.0)
            }
            _ => (),
        }
    }

    fn show(self, app: &App, shown: Option<Self>) {
        if shown == Some(self) {
            return;
        }
        app.send_json(LOOK, crate::app::json(&self));
        if shown.is_some_and(|shown| shown.less_motion) != self.less_motion {
            app.shared().mailbox.ask(Ask::MoveLess(self.less_motion));
        }
    }
}

/// Keeps the interface up to date for as long as the app runs, and says when it is for the first
/// time.
pub(super) async fn follow(app: App, known: oneshot::Sender<()>) {
    if let Some(bus) = app.bus()
        && let Err(error) = keep_up(&app, bus, known).await
    {
        eprintln!("adler: the system doesn't say how apps should look: {error}");
    }
}

async fn keep_up(
    app: &App,
    bus: &zbus::Connection,
    known: oneshot::Sender<()>,
) -> zbus::Result<()> {
    let settings = SettingsProxy::builder(bus)
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await?;
    let mut changes = settings.receive_setting_changed().await?;
    let mut look = Look::ORDINARY;
    for (namespace, keys) in settings.read_all(&[APPEARANCE, INTERFACE]).await? {
        for (key, value) in keys {
            look.read(&namespace, &key, &value);
        }
    }
    look.show(app, None);
    let _ = known.send(());
    while let Some(change) = changes.next().await {
        let change = change.args()?;
        let before = look;
        look.read(change.namespace, change.key, &change.value);
        look.show(app, Some(before));
    }
    Ok(())
}
