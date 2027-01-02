mod apply;
mod deliveries;
mod desktop;
#[cfg(debug_assertions)]
mod draft;
mod events;
mod failures;
mod frames;
mod natives;
mod ops;
mod props;
mod rejections;
mod runtime;
mod timers;
mod watched;
mod windows;

pub use adler_apps::{
    AppChanges, FoundApp, InstalledApp, data_folders, find_app, find_icon, installed_apps, open,
    run, set_launch_environment,
};
pub use adler_engine::{Interface, Tasks, interface};
pub use deliveries::{Call, Delivery, Payload};
pub use desktop::{Cursor, EditedText, LayerSize, Request, Toplevel};
pub use events::{ListedProperty, ListedSource, ScreenOutput};
pub use failures::report_script_errors;
pub use frames::Frame;
pub use runtime::{Script, ScriptKey};

/// Starts V8 ahead of the first [`Script`], which otherwise does.
pub fn start_engine() {
    adler_engine::start(adler_engine::Workers::PerCore);
}

pub type Error = Box<dyn std::error::Error + Send + Sync>;
