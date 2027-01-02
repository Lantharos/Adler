//! Shows a new version of the interface in the running window whenever its bundler writes one.
//! Development builds do so when `ADLER_INTERFACE` is the path of a bundled script.

use std::collections::{BTreeMap, HashMap};
use std::mem::{Discriminant, discriminant};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::PathBuf;

use adler_script::{Delivery, Script};
use rustix::fs::inotify::{self, CreateFlags, WatchFlags};

use super::Running;
use crate::feed::Update;
use crate::{Error, Event};

const VARIABLE: &str = "ADLER_INTERFACE";
/// The topic an interface finds what it kept in, which it also does after it changed.
const KEPT: &str = "adler.restored";

pub(super) struct Draft {
    script: PathBuf,
    changes: OwnedFd,
    version: u32,
    /// The last value of every topic.
    topics: BTreeMap<String, String>,
    /// The last event of every kind that says how things are.
    state: HashMap<Discriminant<Event>, Event>,
}

impl AsFd for Draft {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.changes.as_fd()
    }
}

impl Draft {
    pub(super) fn wanted() -> Result<Option<Self>, Error> {
        let Some(script) = std::env::var_os(VARIABLE).map(PathBuf::from) else {
            return Ok(None);
        };
        let folder = script.parent().filter(|folder| folder.is_dir());
        let folder =
            folder.ok_or_else(|| format!("{VARIABLE} has to be the full path of a script"))?;
        let changes = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?;
        inotify::add_watch(
            &changes,
            folder,
            WatchFlags::MOVED_TO | WatchFlags::CLOSE_WRITE,
        )?;
        Ok(Some(Self {
            script,
            changes,
            version: 0,
            topics: BTreeMap::new(),
            state: HashMap::new(),
        }))
    }

    /// Starts the newest version. The one before goes on when it fails, so that only says why.
    pub(super) fn start(&mut self, script: &mut Script) -> bool {
        let topics: Vec<_> = self
            .topics
            .iter()
            .map(|(topic, json)| (topic.as_str(), json.as_str()))
            .collect();
        self.version += 1;
        script
            .start_draft(&self.script, self.version, &topics)
            .inspect_err(|error| eprintln!("adler: {}: {error}", self.script.display()))
            .is_ok()
    }

    /// Whether the script is among the files that changed.
    fn changed(&self) -> Result<bool, Error> {
        let mut buffer = [std::mem::MaybeUninit::uninit(); 4096];
        let mut reader = inotify::Reader::new(&self.changes, &mut buffer);
        let mut changed = false;
        loop {
            match reader.next() {
                Ok(event) => {
                    changed |= event.file_name().map(|name| name.to_bytes())
                        == self.script.file_name().map(|name| name.as_encoded_bytes());
                }
                Err(rustix::io::Errno::AGAIN) => return Ok(changed),
                Err(error) => return Err(error.into()),
            }
        }
    }

    pub(super) fn topic(&mut self, topic: &str, json: &str) {
        self.topics.insert(topic.to_owned(), json.to_owned());
    }

    pub(super) fn read(&mut self, updates: &[Update], deliveries: &[Delivery]) {
        for Update { topic, json } in updates {
            self.topic(topic, json);
        }
        for delivery in deliveries {
            if let Delivery::Topic(topic, json) = delivery {
                self.topic(topic, json);
            }
        }
    }

    pub(super) fn keep(&mut self, json: &str) {
        self.topic(KEPT, json);
    }

    pub(super) fn event(&mut self, event: &Event) {
        if let Some(event) = event.lasting() {
            self.state.insert(discriminant(&event), event);
        }
    }
}

impl Running {
    /// Lets a new version of the interface take over, if there is one and it starts.
    pub(super) fn renew(&mut self) -> Result<(), Error> {
        let Some(draft) = &mut self.draft else {
            return Ok(());
        };
        if !draft.changed()? {
            return Ok(());
        }
        let mut next = Script::new(self.app.fonts.clone());
        if !draft.start(&mut next) {
            return Ok(());
        }
        let state: Vec<Event> = draft.state.values().filter_map(Event::lasting).collect();
        for request in self.script.give_way(next, &mut self.app.scene)? {
            self.carry_out(request)?;
        }
        self.edited = None;
        self.focusing = None;
        for event in state {
            self.handle(event, &[])?;
        }
        self.app.hover_stale = true;
        Ok(())
    }
}
