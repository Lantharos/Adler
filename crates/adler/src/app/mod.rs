mod mailbox;
mod state;
mod threads;
mod topics;
mod writing;

use std::borrow::Cow;
use std::future::Future;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

use adler_shell::{Ask, Delivery, Frame, GridUpdate, Image, ScreenEvent, ScreenUpdate};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::sync::{mpsc, oneshot};

pub(crate) use mailbox::{Mailbox, Pending};
pub use state::State;
pub(crate) use state::{drop_all, find, give};
pub use threads::{blocking, spawn};
pub use topics::{Channel, Event, Topic};
pub(crate) use topics::{EventInfo, TopicInfo};
pub(crate) use writing::replace;

use crate::Launch;
use crate::desktop::Desktop;
use crate::start::{Languages, MESSAGES, file_uri};

/// The running app: a handle to keep wherever it is needed. It is cheap to clone, and works from
/// every thread.
#[derive(Clone)]
pub struct App(Arc<Shared>);

pub(crate) struct Shared {
    pub(crate) id: String,
    /// What people know the app as.
    pub(crate) title: String,
    /// What starts the app at sign-in passes it these.
    pub(crate) sign_in_arguments: &'static [&'static str],
    pub(crate) runtime: tokio::runtime::Handle,
    pub(crate) desktop: Desktop,
    pub(crate) mailbox: Mailbox,
    pub(crate) bus: OnceLock<zbus::Connection>,
    pub(crate) portal_parent: Mutex<String>,
    pub(crate) restored: Option<serde_json::Value>,
    pub(crate) launch: Mutex<Launch>,
    pub(crate) languages: Languages,
    pub(crate) work: mpsc::UnboundedSender<Work>,
    pub(crate) screens: Mutex<Vec<mpsc::UnboundedSender<(u32, ScreenEvent)>>>,
}

/// Something another thread started on the app's own.
pub(crate) type Work = std::pin::Pin<Box<dyn Future<Output = ()> + Send>>;

impl App {
    pub(crate) fn new(shared: Shared) -> Self {
        Self(Arc::new(shared))
    }

    pub(crate) fn shared(&self) -> &Shared {
        &self.0
    }

    /// What the system knows the app as, such as `org.example.Notes`.
    pub fn id(&self) -> &str {
        &self.0.id
    }

    /// The folder for what the app saves, which exists once this returns.
    pub fn data_folder(&self) -> std::io::Result<PathBuf> {
        let folder = dirs::data_dir()
            .ok_or_else(|| std::io::Error::other("there is no folder for data"))?
            .join(self.id());
        std::fs::create_dir_all(&folder)?;
        Ok(folder)
    }

    /// Gives the interface the new value of a topic.
    pub fn send<T: Serialize + ?Sized>(&self, topic: &Topic<T>, value: &T) {
        self.send_json(topic.name(), json(value));
    }

    pub(crate) fn send_json(&self, name: &'static str, json: String) {
        self.0.mailbox.topic(name, json);
    }

    /// Tells the interface that something happened.
    pub fn emit<T: crate::commands::Reply>(&self, event: &Event<T>, value: T) {
        self.0
            .mailbox
            .deliver(Delivery::Event(event.name(), value.payload()));
    }

    /// Keeps something for the app's commands, which ask for it with [`State`]. It stays on the app's
    /// own thread, so it needs no locks.
    pub fn manage<T: 'static>(&self, value: T) -> State<T> {
        give(Rc::new(value))
    }

    /// What [`manage`](Self::manage) keeps of this type.
    pub fn state<T: 'static>(&self) -> State<T> {
        find().unwrap_or_else(|| {
            panic!(
                "no {} here: give it to `app.manage` in setup, and ask for it on the app's own thread",
                std::any::type_name::<T>()
            )
        })
    }

    /// Starts something on the app's own thread, from whichever thread this is called.
    pub fn spawn(&self, work: impl Future<Output = ()> + Send + 'static) {
        let _ = self.0.work.send(Box::pin(work));
    }

    /// Brings the window forward, also when it was hidden. What the person just clicked in the tray or
    /// a notification lets it do so.
    pub fn present(&self) {
        self.present_with(self.0.desktop.take_token());
    }

    /// Brings the window forward with the activation token of what the person clicked.
    pub fn present_with(&self, token: Option<String>) {
        self.0.mailbox.ask(Ask::Present(token));
    }

    /// Takes the window off the screen while the app keeps running. Nothing is drawn meanwhile, and its
    /// graphics memory is free for others. In setup it keeps the window from opening at all, until
    /// [`present`](Self::present) or the person opening the app again brings it there.
    pub fn hide(&self) {
        self.0.mailbox.ask(Ask::Hide);
    }

    pub fn quit(&self) {
        self.0.mailbox.ask(Ask::Quit);
    }

    /// Opens a link, or a file by its full path, in the app the person uses for it.
    pub fn open(&self, target: impl AsRef<str>) {
        let target = target.as_ref();
        let uri = match target.strip_prefix('/') {
            Some(_) => file_uri(target),
            None => target.to_owned(),
        };
        self.0.mailbox.ask(Ask::Open(uri));
    }

    /// A token that lets a window of another app come forward, for the app you are about to start.
    pub async fn activation_token(&self) -> Option<String> {
        let (give, receive) = oneshot::channel();
        self.0.mailbox.ask(Ask::Token(Box::new(move |token| {
            let _ = give.send(token);
        })));
        receive.await.ok().flatten()
    }

    /// What portals call the window, so their dialogs open on top of it. Empty while there is none.
    pub fn portal_parent(&self) -> String {
        self.0.portal_parent.lock().unwrap().clone()
    }

    /// The connection to the session bus, unless the session has none.
    pub fn bus(&self) -> Option<&zbus::Connection> {
        self.0.bus.get()
    }

    /// What the app was opened with last.
    pub fn launch(&self) -> Launch {
        self.0.launch.lock().unwrap().clone()
    }

    /// What the window kept before the desktop closed it, unless it opens fresh.
    pub fn restored<T: DeserializeOwned>(&self) -> Option<T> {
        T::deserialize(self.0.restored.as_ref()?).ok()
    }

    /// The language the interface is in, such as `de` or `pt-BR`.
    pub fn language(&self) -> String {
        self.0.languages.current()
    }

    /// Changes the interface to another language, as far as the app speaks it.
    pub fn use_language(&self, language: &str) {
        let messages = self.0.languages.change(language);
        self.send_json(MESSAGES, json(&messages));
    }

    /// Shows a picture wherever the interface has an image with the source `frame:<name>`, or nothing
    /// there. Only the last one counts when several come between two frames.
    pub fn frame(&self, name: impl Into<Cow<'static, str>>, image: Option<Image>) {
        self.0.mailbox.frame(Frame {
            name: name.into(),
            image,
        });
    }

    /// Changes text in cells, which the interface shows with `<grid>`.
    pub fn grid(&self, update: GridUpdate) {
        self.0.mailbox.grid(update);
    }

    /// Changes the screen of another system, which the interface shows with `<screen>`.
    pub fn screen(&self, update: ScreenUpdate) {
        self.0.mailbox.screen(update);
    }

    /// What happens from now on to the window's screens, with the number each one goes by.
    pub fn screen_events(&self) -> mpsc::UnboundedReceiver<(u32, ScreenEvent)> {
        let (events, receive) = mpsc::unbounded_channel();
        self.0.screens.lock().unwrap().push(events);
        receive
    }
}

pub(crate) fn json(value: &(impl Serialize + ?Sized)) -> String {
    serde_json::to_string(value).unwrap_or_else(|error| {
        panic!("a value for the interface can't be written as JSON: {error}")
    })
}
