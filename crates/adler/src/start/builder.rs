use std::future::Future;
use std::pin::Pin;

use adler_shell::{Error, Interface};

use super::{Language, Launch};
use crate::app::{EventInfo, TopicInfo};
use crate::commands::CommandInfo;
use crate::{App, Result};

/// What `App.toml` and the interface come to, which `adler_build` writes for [`app!`](crate::app!).
#[derive(Clone, Copy)]
pub struct Manifest {
    /// What the system knows the app as, such as `org.example.Notes`.
    pub id: &'static str,
    pub title: &'static str,
    pub size: WindowSize,
    pub single_instance: bool,
    /// What starts the app at sign-in passes it these.
    pub sign_in_arguments: &'static [&'static str],
    pub interface: Interface,
    /// The app's messages, the English ones first.
    pub languages: &'static [Language],
    /// The English messages that the bindings declare, which leaves out the ones of plugins.
    pub messages: &'static str,
    /// The TypeScript module that development builds can write.
    pub bindings: Option<&'static str>,
}

/// How large a window opens, and how small it can get.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowSize {
    pub width: u32,
    pub height: u32,
    pub min_width: u32,
    pub min_height: u32,
}

/// Everything the app does on its own thread, from setup until its window closes.
pub type AppFuture = Pin<Box<dyn Future<Output = ()>>>;

pub(super) type Setup = Box<dyn FnOnce(App) -> Pin<Box<dyn Future<Output = Result>>> + Send>;
pub(super) type Executor = Box<dyn FnOnce(AppFuture) + Send>;
pub(super) type OnLaunch = Box<dyn FnMut(&App, &Launch) + Send>;

/// An app about to start, which [`app!`](crate::app!) makes.
#[must_use = "an app only starts with `run`"]
pub struct Builder {
    pub(crate) manifest: Manifest,
    pub(super) title: String,
    pub(super) app_id: String,
    /// The window this one is a dialog of, as portals call it.
    pub(super) dialog_of: Option<String>,
    pub(super) instance: Option<String>,
    pub(super) restores: bool,
    pub(super) language: Option<String>,
    pub(super) launch: Option<Launch>,
    pub(crate) commands: Vec<CommandInfo>,
    pub(crate) topics: Vec<TopicInfo>,
    pub(crate) events: Vec<EventInfo>,
    pub(super) setups: Vec<Setup>,
    pub(super) on_launch: Option<OnLaunch>,
    pub(super) executor: Option<Executor>,
}

impl Builder {
    pub fn new(manifest: Manifest) -> Self {
        let id = thermal_apps::AppEnvironment::current().app_id(manifest.id);
        Self {
            title: manifest.title.to_owned(),
            instance: manifest.single_instance.then(|| id.clone()),
            app_id: id,
            dialog_of: None,
            restores: true,
            language: None,
            launch: None,
            commands: Vec::new(),
            topics: Vec::new(),
            events: Vec::new(),
            setups: Vec::new(),
            on_launch: None,
            executor: None,
            manifest,
        }
    }

    /// What the system knows the app as, such as `org.example.Notes`.
    pub fn id(&self) -> &str {
        &self.app_id
    }

    /// The functions the interface can call, as [`commands!`](crate::commands!) lists them.
    pub fn commands(mut self, commands: impl IntoIterator<Item = CommandInfo>) -> Self {
        self.commands.extend(commands);
        self
    }

    /// The values the interface follows, as [`topics!`](crate::topics!) lists them.
    pub fn topics(mut self, topics: impl IntoIterator<Item = TopicInfo>) -> Self {
        self.topics.extend(topics);
        self
    }

    /// What the interface can listen for, as [`events!`](crate::events!) lists it.
    pub fn events(mut self, events: impl IntoIterator<Item = EventInfo>) -> Self {
        self.events.extend(events);
        self
    }

    /// Prepares the app, before its interface starts. What it sends is there for the very first
    /// frame.
    pub fn setup(mut self, setup: impl FnOnce(App) -> Result + Send + 'static) -> Self {
        self.setups
            .push(Box::new(|app| Box::pin(std::future::ready(setup(app)))));
        self
    }

    /// Like [`setup`](Self::setup), for work that waits for something. The window stays closed until
    /// all of it is done, so leave what can come later to [`spawn`](crate::spawn).
    pub fn setup_async(mut self, setup: impl AsyncFnOnce(App) -> Result + Send + 'static) -> Self {
        self.setups
            .push(Box::new(|app| Box::pin(async move { setup(app).await })));
        self
    }

    /// Adds what a library brings along, which is a function that does so.
    pub fn plugin(self, plugin: impl FnOnce(Self) -> Self) -> Self {
        plugin(self)
    }

    /// Does something when the app is opened again while it runs. Its window comes forward by itself.
    pub fn on_launch(mut self, on_launch: impl FnMut(&App, &Launch) + Send + 'static) -> Self {
        self.on_launch = Some(Box::new(on_launch));
        self
    }

    /// Runs the app's thread in another way, for libraries that bring their own main loop. Tokio is
    /// there all the same.
    pub fn executor(mut self, executor: impl FnOnce(AppFuture) + Send + 'static) -> Self {
        self.executor = Some(Box::new(executor));
        self
    }

    /// The name on the session bus by which the app finds the copy of it that already runs.
    pub fn instance(mut self, name: impl Into<String>) -> Self {
        self.instance = Some(name.into());
        self
    }

    /// Lets the app run more than once, with a window each.
    pub fn many_instances(mut self) -> Self {
        self.instance = None;
        self
    }

    /// Opens the window for this launch instead of how the process was started.
    pub fn launch(mut self, launch: Launch) -> Self {
        self.launch = Some(launch);
        self
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.manifest.size.width = width;
        self.manifest.size.height = height;
        self
    }

    /// The app id of this window, which decides its icon and the app it is grouped with.
    pub fn app_id(mut self, app_id: impl Into<String>) -> Self {
        self.app_id = app_id.into();
        self
    }

    /// Makes the window a dialog of another one, which can belong to another program. `parent` is
    /// what portals call that window.
    pub fn dialog_of(mut self, parent: impl Into<String>) -> Self {
        self.dialog_of = Some(parent.into());
        self.instance = None;
        self.restores = false;
        self
    }

    /// Leaves the window out when the desktop brings back what was open.
    pub fn never_restored(mut self) -> Self {
        self.restores = false;
        self
    }

    /// Starts in this language rather than the person's own.
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = Some(language.into());
        self
    }

    /// Opens the window and runs the app until it closes. Returns right away when the app already
    /// runs, which then got the launch.
    #[cfg_attr(not(debug_assertions), expect(unused_mut))]
    pub fn run(mut self) -> Result<(), Error> {
        #[cfg(debug_assertions)]
        if let Some(languages) = super::draft::languages() {
            self.manifest.languages = languages;
            self.manifest.messages = languages[0].source;
        }
        #[cfg(debug_assertions)]
        if let Some(wanted) = crate::bindings::wanted() {
            return crate::bindings::run(&self, wanted);
        }
        super::running::run(self)
    }
}
