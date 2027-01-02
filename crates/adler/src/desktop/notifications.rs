use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

pub use thermal_desktop::Urgency;
use thermal_desktop::{NotificationAction, NotificationEvent, Notifier};

use super::{Handler, Hearer};
use crate::App;

/// How many notifications can still be answered, as not every desktop says when one is gone.
const ANSWERED: usize = 256;

static UNNAMED: AtomicU32 = AtomicU32::new(0);

/// Something to tell the person while they may be doing something else.
///
/// ```
/// # use adler::{App, Notification};
/// # fn show(app: &App) {
/// app.notify(
///     Notification::new("The tea is ready")
///         .body("It has been in for four minutes.")
///         .button("One more minute", |app| app.emit(&MORE, 1)),
/// );
/// # }
/// # static MORE: adler::Event<u32> = adler::Event::new("more");
/// ```
pub struct Notification {
    shown: thermal_desktop::Notification,
    answers: Answers,
}

#[derive(Default)]
struct Answers {
    click: Option<Handler>,
    buttons: Vec<Button>,
}

#[derive(Clone)]
enum Button {
    Does(Handler),
    Replies(Hearer<String>),
}

impl Notification {
    pub fn new(title: impl Into<String>) -> Self {
        let number = UNNAMED.fetch_add(1, Ordering::Relaxed);
        Self {
            shown: thermal_desktop::Notification::new(format!("adler-{number}"), title),
            answers: Answers::default(),
        }
    }

    /// The name it can be closed by. It takes the place of a notification with the same one.
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.shown.id = id.into();
        self
    }

    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.shown = self.shown.body(body);
        self
    }

    /// A picture in place of the app's icon, such as the sender's.
    pub fn icon(mut self, file: impl Into<PathBuf>) -> Self {
        self.shown = self.shown.icon(file);
        self
    }

    /// A larger picture, which not every desktop shows.
    pub fn image(mut self, file: impl Into<PathBuf>) -> Self {
        self.shown = self.shown.image(file);
        self
    }

    pub fn urgency(mut self, urgency: Urgency) -> Self {
        self.shown = self.shown.urgency(urgency);
        self
    }

    /// Makes no sound.
    pub fn silent(mut self) -> Self {
        self.shown = self.shown.silent(true);
        self
    }

    /// Does something when the person clicks it. The window comes forward by itself.
    pub fn on_click(mut self, work: impl Fn(&App) + Send + Sync + 'static) -> Self {
        self.answers.click = Some(Arc::new(work));
        self
    }

    /// Adds a button. The window stays where it is unless `work` calls [`App::present`].
    pub fn button(
        self,
        label: impl Into<String>,
        work: impl Fn(&App) + Send + Sync + 'static,
    ) -> Self {
        let id = self.next();
        self.add(
            NotificationAction::button(id, label),
            Button::Does(Arc::new(work)),
        )
    }

    /// Adds a button the person can write an answer with. Desktops without that show a plain button,
    /// which gives an empty answer.
    pub fn reply(
        self,
        label: impl Into<String>,
        placeholder: impl Into<String>,
        work: impl Fn(&App, String) + Send + Sync + 'static,
    ) -> Self {
        let id = self.next();
        self.add(
            NotificationAction::reply(id, label, placeholder),
            Button::Replies(Arc::new(work)),
        )
    }

    fn next(&self) -> String {
        self.answers.buttons.len().to_string()
    }

    fn add(mut self, action: NotificationAction, button: Button) -> Self {
        self.shown = self.shown.action(action);
        self.answers.buttons.push(button);
        self
    }
}

#[derive(Default)]
pub(super) struct Notifications {
    notifier: OnceLock<Notifier>,
    open: Mutex<VecDeque<(String, Answers)>>,
}

impl Notifications {
    fn remember(&self, id: &str, answers: Answers) {
        let mut open = self.open.lock().unwrap();
        open.retain(|(known, _)| known != id);
        open.push_back((id.to_owned(), answers));
        if open.len() > ANSWERED {
            open.pop_front();
        }
    }

    fn forget(&self, id: &str) {
        self.open.lock().unwrap().retain(|(known, _)| known != id);
    }

    /// Waits until the desktop has every notification sent so far.
    pub(super) async fn sent(&self) {
        if let Some(notifier) = self.notifier.get() {
            notifier.sent().await;
        }
    }

    fn find<T>(&self, id: &str, find: impl FnOnce(&Answers) -> Option<T>) -> Option<T> {
        let open = self.open.lock().unwrap();
        find(&open.iter().find(|(known, _)| known == id)?.1)
    }
}

impl App {
    /// Shows a notification. The desktop keeps it when the window is hidden or closed, but only a
    /// running app hears what the person does with it.
    pub fn notify(&self, notification: Notification) {
        let Notification { shown, answers } = notification;
        let notifications = &self.shared().desktop.notifications;
        notifications.remember(&shown.id, answers);
        notifications
            .notifier
            .get_or_init(|| {
                let app = self.clone();
                let hear = Arc::new(move |event| app.notification_event(event));
                Notifier::new(self.id(), &self.shared().title, hear)
            })
            .show(shown);
    }

    /// Takes back the notification with this id.
    pub fn close_notification(&self, id: &str) {
        let notifications = &self.shared().desktop.notifications;
        notifications.forget(id);
        if let Some(notifier) = notifications.notifier.get() {
            notifier.close(id);
        }
    }

    fn notification_event(&self, event: NotificationEvent) {
        let notifications = &self.shared().desktop.notifications;
        match event {
            NotificationEvent::Clicked {
                id,
                activation_token,
            } => {
                let click = notifications.find(&id, |answers| answers.click.clone());
                self.clicked(activation_token, move |app| {
                    app.present();
                    if let Some(click) = click {
                        click(app);
                    }
                });
            }
            NotificationEvent::Action {
                id,
                action,
                reply,
                activation_token,
            } => {
                let button = notifications.find(&id, |answers| {
                    answers.buttons.get(action.parse::<usize>().ok()?).cloned()
                });
                self.clicked(activation_token, move |app| match button {
                    Some(Button::Does(work)) => work(app),
                    Some(Button::Replies(work)) => work(app, reply.unwrap_or_default()),
                    None => (),
                });
            }
            NotificationEvent::Closed(id) => notifications.forget(&id),
            NotificationEvent::Failed { id, message } => {
                notifications.forget(&id);
                eprintln!("adler: a notification can't be shown: {message}");
            }
        }
    }
}
