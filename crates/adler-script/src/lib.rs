mod desktop;
mod ops;
mod props;
mod runtime;

pub use desktop::{Toplevel, ToplevelRequest};
pub use runtime::{Script, ScriptKey};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
