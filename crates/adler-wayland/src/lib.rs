mod input;
mod keyboard;
mod seat;
mod state;
mod window;

pub use input::{CursorShape, InputEvent, Key, Modifiers, PointerButton};
pub use kbvm::{Keysym, syms};
pub use window::{Changes, Window, WindowOptions};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
