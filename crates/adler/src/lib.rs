mod app;
mod covers;
mod decorations;
mod feed;
mod layers;
mod placement;
mod popups;
mod script;

pub use adler_scene::{
    Align, Border, Color, Element, Fit, Image, Listen, Motion, Node, Picture, PointerEvent,
    PopupPlacement, Scene, Side, Spring, Transform, Variants, Visual, taffy,
};
pub use adler_script::{FoundApp, find_app, find_icon, set_launch_environment};
pub use adler_text::{FontFamily, TextAlign, TextStyle};
pub use adler_wayland::{
    Edges, Key, KeyboardMode, Keysym, Layer, LayerOptions, Modifiers, Role, SurfaceId, Wake,
    Window, syms,
};
pub use app::{App, AppOptions, Event};
pub use feed::{Feed, Update};
pub use script::run_script;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
