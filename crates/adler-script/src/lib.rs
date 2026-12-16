mod apps;
mod desktop;
mod events;
mod natives;
mod ops;
mod props;
mod runtime;
mod timers;

pub use apps::{FoundApp, find_app, find_icon, set_launch_environment};
pub use desktop::{Cursor, LayerSize, Request, Toplevel};
pub use events::{ListedProperty, ListedSource, ScreenOutput};
pub use runtime::{Script, ScriptKey};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
