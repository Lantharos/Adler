//! The app's two threads: the window's, which `run` takes over, and the app's own.

use std::collections::HashMap;
use std::os::fd::RawFd;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use adler_shell::{AppOptions, Call, Delivery, Error, Role, run_script};
use rustix::io::fcntl_dupfd_cloexec;
use tokio::sync::{mpsc, oneshot};
use tokio::task::LocalSet;
use tokio::time::timeout;

use super::builder::{Builder, OnLaunch, Setup};
use super::restoring::Kept;
use super::window::Window;
use super::{Instance, Languages, Launch, MESSAGES, look};
use crate::app::{Mailbox, Shared, TopicInfo, json};
use crate::commands::{Answer, Arguments, CommandInfo, Working};
use crate::desktop::{self, Desktop};
use crate::{App, Result};

/// How long the other copy of an app gets to take a launch.
const HANDOVER: Duration = Duration::from_secs(10);
/// How long the first frame waits to hear how the system looks.
const LOOK: Duration = Duration::from_millis(250);
/// How long an app gets to finish once its window is gone.
const FAREWELL: Duration = Duration::from_secs(2);
/// More files than an app has open by its first frame.
const OPEN_FILES: RawFd = 256;

/// What the window passes on to the app's thread.
pub(super) enum Incoming {
    Command(Call),
    Keep(String),
    /// The window is gone. It was closed, unless the desktop went away.
    Gone {
        closed: bool,
    },
}

/// What the window needs to open.
struct Opening {
    app: App,
    /// What tells the window from others when it comes back.
    tag: Option<String>,
}

/// Makes room for the files an app opens while it still has one thread. Once there are more, the
/// kernel stops whichever of them runs out of room for several milliseconds.
fn make_room_for_files() {
    let _ = fcntl_dupfd_cloexec(std::io::stdin(), OPEN_FILES - 1);
}

pub(super) fn run(mut builder: Builder) -> Result<(), Error> {
    make_room_for_files();
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    super::memory::give_back_large_buffers();
    let (title, app_id, size) = (
        builder.title.clone(),
        builder.app_id.clone(),
        builder.manifest.size,
    );
    let interface = builder.manifest.interface;
    let dialog_of = builder.dialog_of.take();
    let (incoming, from_window) = mpsc::unbounded_channel();
    let (opening, opened) = channel();
    let (ready, setup_done) = channel();
    let (alive, over) = channel::<()>();
    let thread = std::thread::Builder::new()
        .name("app".into())
        .spawn(move || {
            live(builder, opening, ready, from_window);
            drop(alive);
        })?;
    adler_shell::warm_up();
    let Ok(opening) = opened.recv() else {
        return Err("the app stopped while it was starting".into());
    };
    let Some(Opening { app, tag }) = opening? else {
        return Ok(());
    };
    let role = match dialog_of {
        Some(parent) => Role::Dialog {
            title,
            app_id,
            parent,
        },
        None => Role::Toplevel {
            title,
            app_id,
            tag,
            min_size: (size.min_width, size.min_height),
        },
    };
    let result = run_script(
        AppOptions {
            role,
            width: size.width,
            height: size.height,
            list_toplevels: false,
            reopen_lost: false,
        },
        interface,
        vec![Box::new(Window::new(app, incoming.clone(), setup_done))],
    );
    let _ = incoming.send(Incoming::Gone {
        closed: result.is_ok(),
    });
    finish(thread, over)?;
    result
}

fn finish(thread: std::thread::JoinHandle<()>, over: Receiver<()>) -> Result<(), Error> {
    match over.recv_timeout(FAREWELL) {
        Err(RecvTimeoutError::Timeout) => {
            eprintln!("adler: the app is still busy, so it ends without finishing");
            Ok(())
        }
        _ => thread
            .join()
            .map_err(|_| "the app stopped with an error".into()),
    }
}

/// The app's thread, from its start to its end.
fn live(
    mut builder: Builder,
    opening: Sender<Result<Option<Opening>, Error>>,
    ready: Sender<Result<(), Error>>,
    incoming: mpsc::UnboundedReceiver<Incoming>,
) {
    let executor = builder.executor.take();
    let mut tokio = match executor {
        None => tokio::runtime::Builder::new_current_thread(),
        Some(_) => tokio::runtime::Builder::new_multi_thread(),
    };
    let tokio = match tokio.worker_threads(1).enable_all().build() {
        Ok(tokio) => tokio,
        Err(error) => {
            let _ = opening.send(Err(error.into()));
            return;
        }
    };
    thermal_desktop::use_async_runtime(tokio.handle().clone());
    let entered = tokio.enter();
    let tasks = LocalSet::new();
    let life = life(builder, opening, ready, incoming);
    match executor {
        None => {
            tasks.block_on(&tokio, life);
            drop(tasks);
        }
        Some(executor) => {
            let here = tasks.enter();
            executor(Box::pin(async move { tasks.run_until(life).await }));
            drop(here);
        }
    }
    crate::app::drop_all();
    drop(entered);
    tokio.shutdown_background();
}

/// Ends the window too when the app's thread stops with an error, and leaves nothing unsaved.
struct Together(App);

impl Drop for Together {
    fn drop(&mut self) {
        self.0.finish_saving();
        if std::thread::panicking() {
            self.0.quit();
        }
    }
}

async fn life(
    builder: Builder,
    opening: Sender<Result<Option<Opening>, Error>>,
    ready: Sender<Result<(), Error>>,
    mut incoming: mpsc::UnboundedReceiver<Incoming>,
) {
    let launch = builder.launch.unwrap_or_else(Launch::of_process);
    let bus = zbus::Connection::session().await.ok();
    let mut instance = match claim(bus.as_ref(), builder.instance.as_deref(), &launch).await {
        Ok(Claimed::Running) => {
            let _ = opening.send(Ok(None));
            return;
        }
        Ok(Claimed::First(instance)) => instance,
        Err(error) => {
            let _ = opening.send(Err(error));
            return;
        }
    };
    let (tag, restored, mut kept) = match builder.restores {
        true => match Kept::start(&builder.app_id, !launch.arguments.is_empty()) {
            Ok((tag, restored, kept)) => (Some(tag), restored, Some(kept)),
            Err(error) => {
                eprintln!("adler: the window can't be brought back later: {error}");
                (None, None, None)
            }
        },
        false => (None, None, None),
    };
    let mailbox = match Mailbox::new() {
        Ok(mailbox) => mailbox,
        Err(error) => {
            let _ = opening.send(Err(error.into()));
            return;
        }
    };
    let (work, mut started) = mpsc::unbounded_channel();
    let app = App::new(Shared {
        id: builder.app_id,
        title: builder.title,
        sign_in_arguments: builder.manifest.sign_in_arguments,
        runtime: tokio::runtime::Handle::current(),
        desktop: Desktop::default(),
        mailbox,
        bus: bus.map_or_else(OnceLock::new, OnceLock::from),
        portal_parent: Mutex::default(),
        restored,
        launch: Mutex::new(launch.clone()),
        languages: Languages::new(builder.manifest.languages, builder.language),
        work,
        screens: Mutex::default(),
    });
    let _together = Together(app.clone());
    let opened = opening.send(Ok(Some(Opening {
        app: app.clone(),
        tag,
    })));
    if opened.is_err() {
        return;
    }
    crate::spawn(async move {
        while let Some(work) = started.recv().await {
            crate::spawn(work);
        }
    });
    app.send_json("adler.launch", json(&launch));
    app.send_json(MESSAGES, json(&app.shared().languages.messages()));
    #[cfg(debug_assertions)]
    super::draft::follow(app.clone());
    if let Some(restored) = &app.shared().restored {
        app.send_json("adler.restored", restored.to_string());
    }
    if launch.token.is_some() {
        app.present_with(launch.token);
    }
    for topic in &builder.topics {
        if let Some(load) = topic.load {
            load(&app, topic.name);
        }
    }
    let prepared = prepare(&app, builder.setups, &builder.topics).await;
    let failed = prepared.is_err();
    if ready.send(prepared).is_err() || failed {
        return;
    }
    let commands: HashMap<&str, CommandInfo> = builder
        .commands
        .into_iter()
        .map(|command| (command.name, command))
        .collect();
    let mut on_launch = builder.on_launch;
    loop {
        tokio::select! {
            incoming = incoming.recv() => match incoming {
                Some(Incoming::Command(call)) => answer(&app, &commands, call),
                Some(Incoming::Keep(value)) => {
                    if let Some(kept) = &mut kept {
                        kept.keep(value);
                    }
                }
                Some(Incoming::Gone { closed }) => {
                    if let Some(kept) = kept {
                        kept.finish(closed);
                    }
                    app.shared().desktop.finish().await;
                    return;
                }
                None => return,
            },
            launch = next(&mut instance) => opened_again(&app, &mut on_launch, launch),
            () = settle(&mut kept) => (),
        }
    }
}

async fn next(instance: &mut Option<Instance>) -> Launch {
    match instance {
        Some(instance) => instance.next().await,
        None => std::future::pending().await,
    }
}

async fn settle(kept: &mut Option<Kept>) {
    match kept {
        Some(kept) => kept.settle().await,
        None => std::future::pending().await,
    }
}

enum Claimed {
    First(Option<Instance>),
    Running,
}

async fn claim(
    bus: Option<&zbus::Connection>,
    name: Option<&str>,
    launch: &Launch,
) -> Result<Claimed, Error> {
    let (Some(bus), Some(name)) = (bus, name) else {
        return Ok(Claimed::First(None));
    };
    match timeout(HANDOVER, Instance::claim_on(bus, name, launch)).await {
        Ok(Ok(Some(instance))) => Ok(Claimed::First(Some(instance))),
        Ok(Ok(None)) => Ok(Claimed::Running),
        Ok(Err(error)) => {
            Err(format!("{name} can't be claimed on the session bus: {error}").into())
        }
        Err(_) => Err(format!("{name} already runs, but doesn't answer").into()),
    }
}

/// Runs everything that happens before the interface starts.
async fn prepare(app: &App, setups: Vec<Setup>, topics: &[TopicInfo]) -> Result<(), Error> {
    let (known, looked) = oneshot::channel();
    crate::spawn(look::follow(app.clone(), known));
    let running: Vec<_> = setups
        .into_iter()
        .map(|setup| crate::spawn(setup(app.clone())))
        .collect();
    for setup in running {
        setup.await.map_err(|_| "setup stopped with an error")??;
    }
    let _ = timeout(LOOK, looked).await;
    match topics
        .iter()
        .find(|topic| topic.from_setup && !app.shared().mailbox.holds(topic.name))
    {
        Some(topic) => Err(format!(
            "setup has to send the topic \"{}\", which promises to come from there ({})",
            topic.name, topic.place
        )
        .into()),
        None => Ok(()),
    }
}

fn answer(app: &App, commands: &HashMap<&str, CommandInfo>, call: Call) {
    let id = call.id;
    let working = match commands.get(call.name.as_str()) {
        Some(command) => command.run(app.clone(), Arguments::new(call)),
        None => match desktop::answer(app, call) {
            Ok(working) => working,
            Err(name) => {
                let reason = format!("the app has no command named {name}");
                return app.shared().mailbox.deliver(Delivery::Refusal(id, reason));
            }
        },
    };
    match working {
        Working::Done(answer) => reply(app, id, answer),
        Working::Waiting(work) => {
            let app = app.clone();
            crate::spawn(async move { reply(&app, id, work.await) });
        }
    }
}

fn reply(app: &App, call: u32, answer: Answer) {
    app.shared().mailbox.deliver(match answer {
        Ok(value) => Delivery::Answer(call, value),
        Err(reason) => Delivery::Refusal(call, reason),
    });
}

fn opened_again(app: &App, on_launch: &mut Option<OnLaunch>, launch: Launch) {
    app.shared().launch.lock().unwrap().clone_from(&launch);
    if let Some(on_launch) = on_launch {
        on_launch(app, &launch);
    }
    app.send_json("adler.launch", json(&launch));
    app.present_with(launch.token);
}
