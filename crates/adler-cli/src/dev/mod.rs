//! `adler dev`: the app as it is while it's being made, following every change.

pub mod bundler;
pub mod messages;
mod program;
mod sources;

use std::{
    path::PathBuf,
    process::ExitStatus,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::Duration,
};

use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    iterator::Signals,
};

use crate::{
    bindings, build, check, install,
    project::Project,
    ui::{self, Step},
};
use bundler::{Bundled, Bundler};
use program::Program;
use sources::{Change, Sources};

/// How long changes have to stop for before they're acted on, since editors save in several steps.
const SETTLING: Duration = Duration::from_millis(15);

/// How many mistakes are shown at once. The rest usually come from the same one.
const SHOWN: usize = 5;

enum Event {
    /// The interface was bundled, or couldn't be.
    Bundled(Bundled),
    /// The bundler is gone, which it only is when Bun crashes.
    BundlerStopped,
    Built(Result<PathBuf, String>),
    Changed(Change),
    /// The program started as the given one ended.
    Ended(u32, ExitStatus),
    Interrupted,
}

struct Session<'a> {
    project: Arc<Project>,
    arguments: &'a [String],
    events: Receiver<Event>,
    sender: Sender<Event>,
    sources: Sources,
    /// The folders with the messages of libraries.
    libraries: Vec<PathBuf>,
    /// The latest build that worked.
    built: Option<PathBuf>,
    building: bool,
    /// The Rust side changed while it was being built.
    outdated: bool,
    /// An interface the program can show is in the folder it reads from.
    drawable: bool,
    running: Option<Program>,
    started: u32,
}

/// Runs the app until it's closed or Ctrl+C is pressed.
pub fn run(project: Project, arguments: &[String]) -> Result<(), String> {
    bundler::install(&project.root)?;
    let (sender, events) = channel();
    interrupt(sender.clone())?;
    let sources = Sources::watch(&project, sender.clone())?;
    let _bundler = Bundler::start(&project, sender.clone())?;
    let mut session = Session {
        project: Arc::new(project),
        arguments,
        events,
        sender,
        sources,
        libraries: Vec::new(),
        built: None,
        building: false,
        outdated: false,
        drawable: false,
        running: None,
        started: 0,
    };
    session.build();
    session.follow()
}

impl Session<'_> {
    fn follow(&mut self) -> Result<(), String> {
        while let Ok(event) = self.events.recv() {
            match event {
                Event::Bundled(bundled) => self.bundled(bundled)?,
                Event::BundlerStopped => return Err("Bun stopped".to_owned()),
                Event::Built(result) => self.built(result)?,
                Event::Changed(change) => self.changed(change)?,
                Event::Ended(which, status) if which == self.started => {
                    self.running = None;
                    if status.success() {
                        return Ok(());
                    }
                    ui::error(&format!(
                        "{} stopped with {status}. It starts again with the next change",
                        self.project.package.name
                    ));
                }
                Event::Ended(..) => {}
                Event::Interrupted => return Ok(()),
            }
        }
        Ok(())
    }

    /// Builds the Rust side beside everything else, and has it write the bindings.
    fn build(&mut self) {
        if self.building {
            self.outdated = true;
            return;
        }
        self.building = true;
        let project = self.project.clone();
        let sender = self.sender.clone();
        thread::spawn(move || {
            let step = Step::start(format!("Building {}", project.package.name));
            let built = build::debug_within(&project, Some(&step)).and_then(|program| {
                bindings::write(&project, &program)?;
                Ok(program)
            });
            match &built {
                Ok(_) => step.done(&format!("Built {}", project.package.name)),
                Err(_) => drop(step),
            }
            let _ = sender.send(Event::Built(built));
        });
    }

    fn built(&mut self, result: Result<PathBuf, String>) -> Result<(), String> {
        self.building = false;
        if std::mem::take(&mut self.outdated) {
            self.build();
            return Ok(());
        }
        match result {
            Ok(program) => {
                self.sources.follow_program(&program);
                self.built = Some(program);
                self.running = None;
                self.start()
            }
            Err(message) => {
                ui::error(&message);
                if self.built.is_none() {
                    self.sources
                        .follow_crates(self.project.crates().unwrap_or_default());
                }
                Ok(())
            }
        }
    }

    fn bundled(&mut self, bundled: Bundled) -> Result<(), String> {
        if !bundled.problems.is_empty() {
            for problem in bundled.problems.iter().take(SHOWN) {
                ui::error(problem);
            }
            if let Some(more) = bundled.problems.len().checked_sub(SHOWN + 1) {
                ui::hint(&format!(
                    "{} more like these. `adler check` lists them all",
                    more + 1
                ));
            }
            return Ok(());
        }
        if self.libraries != bundled.messages || !self.drawable {
            self.libraries.clone_from(&bundled.messages);
            messages::write(&self.project, &self.libraries, &self.project.development())?;
        }
        self.drawable = true;
        if self.running.is_some() {
            ui::took("Built the interface", bundled.took());
        }
        self.start()
    }

    fn changed(&mut self, change: Change) -> Result<(), String> {
        let mut changes = change;
        let mut others = Vec::new();
        loop {
            match self.events.recv_timeout(SETTLING) {
                Ok(Event::Changed(more)) => changes = changes | more,
                Ok(other) => others.push(other),
                Err(_) => break,
            }
        }
        for other in others {
            let _ = self.sender.send(other);
        }
        if changes.icon {
            install::refresh_icon(&self.project)?;
        }
        if changes.messages {
            self.translated()?;
        }
        if changes.rust {
            self.build();
        }
        Ok(())
    }

    /// Hands the messages to the running app, and the ids of new ones to the interface's types.
    fn translated(&mut self) -> Result<(), String> {
        self.sources.follow_messages()?;
        if let Err(problem) = check::messages(&self.project) {
            ui::error(&problem);
            return Ok(());
        }
        messages::write(&self.project, &self.libraries, &self.project.development())?;
        if let Some(program) = &self.built {
            bindings::write_with_new_messages(&self.project, program)?;
        }
        Ok(())
    }

    /// Opens the app once both of its sides are there, unless it's open.
    fn start(&mut self) -> Result<(), String> {
        let Some(program) = self.built.as_ref().filter(|_| self.drawable) else {
            return Ok(());
        };
        if self.running.is_none() {
            self.started += 1;
            self.running = Some(Program::start(
                &self.project,
                program,
                self.arguments,
                self.started,
                self.sender.clone(),
            )?);
        }
        Ok(())
    }
}

fn interrupt(sender: Sender<Event>) -> Result<(), String> {
    let mut signals = Signals::new([SIGINT, SIGTERM, SIGHUP]).map_err(|error| error.to_string())?;
    thread::spawn(move || {
        for _ in signals.forever() {
            let _ = sender.send(Event::Interrupted);
        }
    });
    Ok(())
}
