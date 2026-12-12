mod dmabuf;
mod glass;
mod input;
mod keyboard;
mod present;
mod role;
mod seat;
mod state;
mod toplevels;
mod window;

pub use glass::{GlassArea, GlassMaterial};
pub use input::{CursorShape, InputEvent, Key, Modifiers, PointerButton};
pub use kbvm::{Keysym, syms};
pub use present::Dmabuf;
pub use role::{Edges, KeyboardMode, Layer, LayerOptions, Role};
pub use toplevels::Toplevel;
pub use window::{Changes, Wake, Window, WindowOptions};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
