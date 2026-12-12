mod app;
mod feed;
mod script;

pub use adler_scene::{
    Border, Color, Element, Fit, Image, Motion, Node, Scene, Spring, Transform, Variants, Visual,
    taffy,
};
pub use adler_text::{TextAlign, TextStyle};
pub use adler_wayland::{
    Edges, Key, KeyboardMode, Keysym, Layer, LayerOptions, Modifiers, Role, Wake, Window, syms,
};
pub use app::{App, AppOptions, Event};
pub use feed::{Feed, Update};
pub use script::run_script;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
