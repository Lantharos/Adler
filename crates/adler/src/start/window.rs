use std::os::fd::BorrowedFd;
use std::sync::mpsc::Receiver;

use adler_shell::{
    Ask, Call, Delivery, Error, Feed, Frame, GridUpdate, ScreenEvent, ScreenUpdate, Update,
};
use tokio::sync::mpsc::UnboundedSender;

use super::running::Incoming;
use crate::App;
use crate::app::Pending;

/// The window's side of the app: what its thread reads from the app's, and passes on to it.
pub(super) struct Window {
    app: App,
    incoming: UnboundedSender<Incoming>,
    /// Hears once how setup went.
    ready: Option<Receiver<Result<(), Error>>>,
    read: Pending,
}

impl Window {
    pub(super) fn new(
        app: App,
        incoming: UnboundedSender<Incoming>,
        ready: Receiver<Result<(), Error>>,
    ) -> Self {
        Self {
            app,
            incoming,
            ready: Some(ready),
            read: Pending::default(),
        }
    }
}

impl Feed for Window {
    fn prepare(&mut self) -> Result<(), Error> {
        let Some(ready) = self.ready.take() else {
            return Ok(());
        };
        ready
            .recv()
            .unwrap_or_else(|_| Err("the app stopped while it was starting".into()))
    }

    fn fd(&self) -> Option<BorrowedFd<'_>> {
        Some(self.app.shared().mailbox.fd())
    }

    fn read(&mut self) -> Vec<Update> {
        self.read = self.app.shared().mailbox.take();
        Vec::new()
    }

    fn deliveries(&mut self) -> Vec<Delivery> {
        std::mem::take(&mut self.read.deliveries)
    }

    fn frames(&mut self) -> Vec<Frame> {
        std::mem::take(&mut self.read.frames)
    }

    fn grids(&mut self) -> Vec<GridUpdate> {
        self.read.take_grids()
    }

    fn screens(&mut self) -> Vec<ScreenUpdate> {
        std::mem::take(&mut self.read.screens)
    }

    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.read.asks)
    }

    fn command(&mut self, call: Call) -> Option<Call> {
        let _ = self.incoming.send(Incoming::Command(call));
        None
    }

    fn keep(&mut self, json: &str) {
        let _ = self.incoming.send(Incoming::Keep(json.to_owned()));
    }

    fn on_screen(&mut self, screen: u32, event: ScreenEvent) {
        self.app
            .shared()
            .screens
            .lock()
            .unwrap()
            .retain(|events| events.send((screen, event)).is_ok());
    }

    fn portal_parent(&mut self, parent: &str) {
        parent.clone_into(&mut self.app.shared().portal_parent.lock().unwrap());
    }
}
