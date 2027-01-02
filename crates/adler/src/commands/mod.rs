//! Commands: functions of the app that its interface calls.

mod arguments;
mod describe;
mod replies;

use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::task::{Context, Poll};

use adler_shell::Payload;

pub use arguments::{Argument, Arguments};
pub use describe::Describe;
#[cfg(debug_assertions)]
pub(crate) use describe::Shape;
pub use replies::{Bytes, Plain, Reply, Returned};

use crate::App;

/// What a command gave, or why it couldn't.
pub type Answer = Result<Payload, String>;

/// A command at work.
pub enum Working {
    Done(Answer),
    Waiting(Pin<Box<dyn Future<Output = Answer>>>),
}

/// A function that `#[command]` prepared for the interface.
pub trait Command {
    const INFO: CommandInfo;
}

#[derive(Clone, Copy)]
#[cfg_attr(not(debug_assertions), expect(dead_code, reason = "for the bindings"))]
pub struct CommandInfo {
    pub(crate) name: &'static str,
    run: fn(App, Arguments) -> Working,
    pub(crate) docs: &'static [&'static str],
    pub(crate) arguments: &'static [(&'static str, Describe)],
    pub(crate) gives: Describe,
}

impl CommandInfo {
    pub const fn new(
        name: &'static str,
        run: fn(App, Arguments) -> Working,
        docs: &'static [&'static str],
        arguments: &'static [(&'static str, Describe)],
        gives: Describe,
    ) -> Self {
        Self {
            name,
            run,
            docs,
            arguments,
            gives,
        }
    }

    /// Runs the command. One that panics fails like any other, and the app goes on.
    pub(crate) fn run(&self, app: App, arguments: Arguments) -> Working {
        match catch_unwind(AssertUnwindSafe(|| (self.run)(app, arguments))) {
            Ok(Working::Waiting(work)) => Working::Waiting(Box::pin(Guarded(work))),
            Ok(done) => done,
            Err(_) => Working::Done(Err(STOPPED.into())),
        }
    }
}

const STOPPED: &str = "the command stopped with an error";

struct Guarded(Pin<Box<dyn Future<Output = Answer>>>);

impl Future for Guarded {
    type Output = Answer;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Answer> {
        catch_unwind(AssertUnwindSafe(|| self.0.as_mut().poll(context)))
            .unwrap_or_else(|_| Poll::Ready(Err(STOPPED.into())))
    }
}
