use std::marker::PhantomData;
use std::panic::Location;
use std::sync::Arc;

use adler_shell::Delivery;

use super::App;
use crate::commands::{Describe, Reply};
use crate::interop::Type;

/// A value the interface follows, such as the list it shows. The last one sent counts, and whoever
/// asks later still gets it.
///
/// ```
/// # use adler::Topic;
/// /// Every note, newest first.
/// static NOTES: Topic<[String]> = Topic::new("notes");
/// ```
pub struct Topic<T: ?Sized> {
    name: &'static str,
    from_setup: bool,
    place: &'static Location<'static>,
    value: PhantomData<fn(&T)>,
}

impl<T: ?Sized> Topic<T> {
    #[track_caller]
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            from_setup: false,
            place: Location::caller(),
            value: PhantomData,
        }
    }

    /// Promises that setup always sends this topic, which the interface can then read without asking
    /// whether it is there yet.
    pub const fn from_setup(self) -> Self {
        Self {
            from_setup: true,
            ..self
        }
    }

    pub(crate) fn name(&self) -> &'static str {
        self.name
    }
}

impl<T: Type + ?Sized> Topic<T> {
    #[doc(hidden)]
    pub fn info(&self) -> TopicInfo {
        TopicInfo {
            name: self.name,
            from_setup: self.from_setup,
            place: self.place,
            describe: Describe::json::<T>(),
            load: None,
        }
    }
}

#[derive(Clone, Copy)]
#[cfg_attr(not(debug_assertions), expect(dead_code, reason = "for the bindings"))]
pub struct TopicInfo {
    pub(crate) name: &'static str,
    pub(crate) from_setup: bool,
    pub(crate) place: &'static Location<'static>,
    pub(crate) describe: Describe,
    /// Sends what the app saved.
    pub(crate) load: Option<fn(&App, &'static str)>,
}

/// Something that happens, such as a finished download. Every one arrives, in order, at whoever
/// listens at that moment.
pub struct Event<T> {
    name: &'static str,
    place: &'static Location<'static>,
    value: PhantomData<fn(T)>,
}

impl<T> Event<T> {
    #[track_caller]
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            place: Location::caller(),
            value: PhantomData,
        }
    }

    pub(crate) fn name(&self) -> &'static str {
        self.name
    }
}

impl<T: Reply> Event<T> {
    #[doc(hidden)]
    pub fn info(&self) -> EventInfo {
        EventInfo {
            name: self.name,
            place: self.place,
            describe: T::DESCRIBE,
        }
    }
}

#[derive(Clone, Copy)]
#[cfg_attr(not(debug_assertions), expect(dead_code, reason = "for the bindings"))]
pub struct EventInfo {
    pub(crate) name: &'static str,
    pub(crate) place: &'static Location<'static>,
    pub(crate) describe: Describe,
}

/// A way for a command to say how it is going while it runs. The interface passes a function, which
/// hears everything that is sent.
pub struct Channel<T> {
    open: Arc<Open>,
    value: PhantomData<fn(T)>,
}

impl<T> Clone for Channel<T> {
    fn clone(&self) -> Self {
        Self {
            open: self.open.clone(),
            value: PhantomData,
        }
    }
}

struct Open {
    app: App,
    id: u32,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.app.shared().mailbox.deliver(Delivery::Closed(self.id));
    }
}

impl<T: Reply> Channel<T> {
    pub(crate) fn open(app: App, id: u32) -> Self {
        Self {
            open: Arc::new(Open { app, id }),
            value: PhantomData,
        }
    }

    pub fn send(&self, value: T) {
        let Open { app, id } = &*self.open;
        app.shared()
            .mailbox
            .deliver(Delivery::Message(*id, value.payload()));
    }
}
