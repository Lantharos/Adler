//! Native apps with Rust behind an interface in TSX.
//!
//! ```ignore
//! use adler::{App, State, Topic, command};
//!
//! /// Every note, newest first.
//! static NOTES: Topic<[Note]> = Topic::new("notes");
//!
//! #[command]
//! async fn add(app: App, notes: State<Notes>, text: String) -> adler::Result<Note> {
//!     let note = notes.add(text).await?;
//!     app.send(&NOTES, &notes.all());
//!     Ok(note)
//! }
//!
//! fn main() -> adler::Result {
//!     adler::app!()
//!         .commands(adler::commands![add])
//!         .topics(adler::topics![NOTES])
//!         .setup(|app| {
//!             app.manage(Notes::open()?);
//!             Ok(())
//!         })
//!         .run()
//! }
//! ```
//!
//! The Rust side of an app runs on one thread of its own, with Tokio entered. State needs no locks
//! there, futures needn't be `Send`, and nothing it does holds up a frame.

mod app;
#[cfg(debug_assertions)]
mod bindings;
mod commands;
mod desktop;
mod start;

pub use adler_macros::{command, data};
pub use adler_shell as shell;
pub use adler_shell::{Error, Image};
pub use app::{App, Channel, Event, State, Topic, blocking, spawn};
pub use commands::Bytes;
pub use desktop::{
    FileDialog, FileFilter, IdleWatch, Notification, PowerEvent, PowerSource, Print, Saved,
    Secrets, Shortcut, SleepBlocker, Tray, TrayItem, Urgency,
};
pub use specta::Type;
pub use start::{AppFuture, Builder, Instance, Language, Launch, Manifest, WindowSize};
pub use zbus;

pub type Result<T = (), E = Error> = std::result::Result<T, E>;

/// Texts that people edit, which the interface shows with `<textEditor>`.
pub mod edit {
    pub use adler_edit::{
        Caret, Command, Document, DocumentState, Edit, Found, Highlighter, Indent, Manners, Query,
        Selection, Text,
    };
}

/// Text in cells, such as a terminal's, for [`App::grid`].
pub mod grid {
    pub use adler_shell::{
        CellLook, Decoration, GridCell, GridCursor, GridCursorShape, GridLayer, GridLine,
        GridPicture, GridRow, GridUpdate,
    };
}

/// Screens of other systems, such as a virtual machine's, for [`App::screen`].
pub mod screen {
    pub use adler_shell::{
        Region, ScreenBuffer, ScreenChange, ScreenCursor, ScreenEvent, ScreenMemory, ScreenPicture,
        ScreenPlane, ScreenUpdate,
    };
}

/// Starts building the app that `App.toml` describes and `adler_build::build` prepared. With a name,
/// it is the one that `adler_build::Build` prepared under it.
#[macro_export]
macro_rules! app {
    () => {
        $crate::app!("app")
    };
    ($name:literal) => {
        $crate::Builder::new(include!(concat!(env!("OUT_DIR"), "/", $name, ".rs")))
    };
}

/// Lists functions marked with `#[command]` for [`Builder::commands`].
#[macro_export]
macro_rules! commands {
    ($($command:path),* $(,)?) => {
        [$(<$command as $crate::interop::Command>::INFO),*]
    };
}

/// Lists topics for [`Builder::topics`].
#[macro_export]
macro_rules! topics {
    ($($topic:path),* $(,)?) => {
        [$($topic.info()),*]
    };
}

/// Lists events for [`Builder::events`].
#[macro_export]
macro_rules! events {
    ($($event:path),* $(,)?) => {
        [$($event.info()),*]
    };
}

/// What the macros and build scripts write code with.
#[doc(hidden)]
pub mod interop {
    pub use adler_shell::Interface;
    pub use serde;
    pub use specta::datatype::DataType;
    pub use specta::{self, Type, Types};

    pub use crate::commands::{
        Argument, Arguments, Command, CommandInfo, Describe, Plain, Reply, Returned, Working,
    };
}
