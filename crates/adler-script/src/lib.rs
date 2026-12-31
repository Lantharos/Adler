mod desktop;
mod events;
mod failures;
mod frames;
mod natives;
mod ops;
mod props;
mod runtime;
mod timers;
mod watched;
mod windows;

pub use adler_apps::{
    AppChanges, FoundApp, InstalledApp, data_folders, find_app, find_icon, installed_apps, open,
    run, set_launch_environment,
};
pub use adler_engine::{Interface, Tasks, interface};
pub use desktop::{Cursor, EditedText, LayerSize, Request, Toplevel};
pub use events::{ListedProperty, ListedSource, ScreenOutput};
pub use failures::report_script_errors;
pub use frames::Frame;
pub use runtime::{Script, ScriptKey};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
