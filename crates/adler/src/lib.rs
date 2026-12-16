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
pub use adler_script::find_icon;
pub use adler_text::{TextAlign, TextStyle};
pub use adler_wayland::{
    Edges, Key, KeyboardMode, Keysym, Layer, LayerOptions, Modifiers, Role, SurfaceId, Wake,
    Window, syms,
};
pub use app::{App, AppOptions, Event};
pub use feed::{Feed, Update};
pub use script::run_script;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
