mod dmabuf;
mod glass;
mod input;
mod keyboard;
mod present;
mod seat;
mod state;
mod window;

pub use glass::GlassMaterial;
pub use input::{CursorShape, InputEvent, Key, Modifiers, PointerButton};
pub use kbvm::{Keysym, syms};
pub use present::Dmabuf;
pub use window::{Changes, Window, WindowOptions};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
