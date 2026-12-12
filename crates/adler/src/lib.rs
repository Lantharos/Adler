mod app;
mod apps;
mod script;

pub use adler_scene::{Border, Color, Element, Fit, Image, Node, Scene, Visual, taffy};
pub use adler_text::TextStyle;
pub use adler_wayland::{Edges, Key, Keysym, Layer, LayerOptions, Modifiers, Role, Window, syms};
pub use app::{App, AppOptions, Event};
pub use script::run_script;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
