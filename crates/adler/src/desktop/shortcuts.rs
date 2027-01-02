use std::collections::HashMap;
use std::sync::Arc;

use thermal_desktop::shortcuts::{ShortcutEvent, follow_shortcuts};
use thermal_desktop::{GlobalShortcutRegistration, async_runtime};
use tokio::sync::oneshot;

use super::Handler;
use crate::{App, Result};

/// Hears the keys a shortcut has now, or that it has none.
type Keys = Arc<dyn Fn(&App, Option<&str>) + Send + Sync>;

/// A key that reaches the app whichever window is in front.
pub struct Shortcut {
    id: String,
    description: String,
    keys: String,
    work: Work,
}

#[derive(Clone, Default)]
struct Work {
    press: Option<Handler>,
    release: Option<Handler>,
    keys: Option<Keys>,
}

impl Shortcut {
    /// `id` is what the desktop remembers the person's choice of keys by, and `description` is what it
    /// tells them the shortcut does.
    pub fn new(id: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            description: description.into(),
            keys: String::new(),
            work: Work::default(),
        }
    }

    /// The keys to suggest, such as `Ctrl+Shift+M`. The person has the last word.
    pub fn keys(mut self, keys: impl Into<String>) -> Self {
        self.keys = keys.into();
        self
    }

    pub fn on_press(mut self, work: impl Fn(&App) + Send + Sync + 'static) -> Self {
        self.work.press = Some(Arc::new(work));
        self
    }

    pub fn on_release(mut self, work: impl Fn(&App) + Send + Sync + 'static) -> Self {
        self.work.release = Some(Arc::new(work));
        self
    }

    /// Hears the keys the shortcut got, in words to show, and again whenever the person changes them.
    /// It has none when another app holds the ones it asked for.
    pub fn on_keys(mut self, work: impl Fn(&App, Option<&str>) + Send + Sync + 'static) -> Self {
        self.work.keys = Some(Arc::new(work));
        self
    }
}

impl App {
    /// Binds the app's global shortcuts in place of the ones it had. Fails where the desktop has no
    /// such thing. The first time the desktop may ask the person, which this waits for.
    pub async fn bind_shortcuts(&self, shortcuts: impl IntoIterator<Item = Shortcut>) -> Result {
        let mut registrations = Vec::new();
        let mut works = HashMap::new();
        for shortcut in shortcuts {
            let keys = match shortcut.keys.as_str() {
                "" => thermal_desktop::Shortcut::new(""),
                keys => thermal_desktop::Shortcut::parse(keys)?,
            };
            registrations.push(GlobalShortcutRegistration {
                id: shortcut.id.clone(),
                shortcut: keys,
                action: shortcut.id.clone(),
                description: Some(shortcut.description),
            });
            works.insert(shortcut.id, shortcut.work);
        }
        let held = &self.shared().desktop.shortcuts;
        if let Some(previous) = held.lock().unwrap().take() {
            previous.abort();
        }
        if registrations.is_empty() {
            return Ok(());
        }
        let (bound, wait) = oneshot::channel();
        let (app, parent) = (self.clone(), self.portal_parent());
        let following = async_runtime().spawn(async move {
            let bound = std::sync::Mutex::new(Some(bound));
            let hear = |event| {
                if matches!(event, ShortcutEvent::Bound(_))
                    && let Some(bound) = bound.lock().unwrap().take()
                {
                    let _ = bound.send(Ok(()));
                }
                app.shortcut_event(&works, event);
            };
            let ended = follow_shortcuts(&registrations, app.id(), &parent, hear).await;
            if let (Err(error), Some(bound)) = (ended, bound.lock().unwrap().take()) {
                let _ = bound.send(Err(error));
            }
        });
        *held.lock().unwrap() = Some(following.abort_handle());
        match wait.await {
            Ok(bound) => Ok(bound?),
            Err(_) => Err("other shortcuts took the place of these".into()),
        }
    }

    fn shortcut_event(&self, works: &HashMap<String, Work>, event: ShortcutEvent) {
        let (activation, press) = match event {
            ShortcutEvent::Bound(bound) => {
                for shortcut in bound {
                    let keys = works.get(&shortcut.id).and_then(|work| work.keys.clone());
                    if let Some(hear) = keys {
                        let app = self.clone();
                        self.spawn(async move { hear(&app, shortcut.keys.as_deref()) });
                    }
                }
                return;
            }
            ShortcutEvent::Pressed(activation) => (activation, true),
            ShortcutEvent::Released(activation) => (activation, false),
        };
        let work = works.get(&activation.id).and_then(|work| match press {
            true => work.press.clone(),
            false => work.release.clone(),
        });
        if let Some(work) = work {
            self.clicked(activation.activation_token, move |app| work(app));
        }
    }
}
