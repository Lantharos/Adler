use std::os::fd::BorrowedFd;

use adler_script::{Call, Delivery};

use crate::{Error, Frame, GridUpdate, ScreenEvent, ScreenUpdate};

/// The new value of a topic the interface follows.
pub struct Update {
    pub topic: &'static str,
    pub json: String,
}

/// Something a feed needs from the window.
pub enum Ask {
    /// Brings the window forward, with the token of whatever wants it there.
    Present(Option<String>),
    /// Takes the window off the screen until something brings it forward.
    Hide,
    /// Hands over a token that lets another app's window come forward.
    Token(Box<dyn FnOnce(Option<String>) + Send>),
    /// Opens a link or a file in the app the person uses for it.
    Open(String),
    /// Whether things should move less, for desktops that don't say so over Wayland.
    MoveLess(bool),
    Quit,
}

/// Where an interface gets what it shows, and where what it does goes.
pub trait Feed {
    /// Waits until everything the first frame shows is there to read.
    fn prepare(&mut self) -> Result<(), Error> {
        Ok(())
    }

    /// What says there is something to read.
    fn fd(&self) -> Option<BorrowedFd<'_>>;

    /// Reads what is new. What came along with it is then there in the methods below.
    fn read(&mut self) -> Vec<Update>;

    fn frames(&mut self) -> Vec<Frame> {
        Vec::new()
    }

    fn grids(&mut self) -> Vec<GridUpdate> {
        Vec::new()
    }

    fn screens(&mut self) -> Vec<ScreenUpdate> {
        Vec::new()
    }

    fn deliveries(&mut self) -> Vec<Delivery> {
        Vec::new()
    }

    fn asks(&mut self) -> Vec<Ask> {
        Vec::new()
    }

    /// Takes a value the interface posted. Returns whether there is something to read now.
    fn receive(&mut self, _topic: &str, _json: &str) -> bool {
        false
    }

    /// Takes a value the interface posted, for feeds that open other apps with a token.
    fn receive_with_activation(
        &mut self,
        topic: &str,
        json: &str,
        _token: &mut dyn FnMut() -> Option<String>,
    ) -> bool {
        self.receive(topic, json)
    }

    /// Takes a command the interface called, or gives it back for another feed.
    fn command(&mut self, call: Call) -> Option<Call> {
        Some(call)
    }

    /// Takes what the interface wants back when the window is restored.
    fn keep(&mut self, _json: &str) {}

    /// Hears what happens to a screen in the window.
    fn on_screen(&mut self, _screen: u32, _event: ScreenEvent) {}

    /// Learns what portals call the window, which is nothing while it is hidden.
    fn portal_parent(&mut self, _parent: &str) {}
}
