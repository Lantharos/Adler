mod accessibility;
mod app;
mod covers;
mod decorations;
mod feed;
mod layers;
mod lost;
mod placement;
mod popups;
mod script;
mod sheets;
mod tandem;

pub use adler_scene::{
    Accessibility, Align, Border, Color, Element, Fit, Image, InkStyle, Listen, Motion, Node,
    Picture, PointerEvent, PopupPlacement, Sample, Scene, Side, Spring, Stroke, Transform,
    Variants, Visual, taffy,
};
pub use adler_script::{
    FoundApp, InstalledApp, Interface, data_folders, find_app, find_icon, installed_apps,
    interface, report_script_errors, set_launch_environment,
};
pub use adler_text::{FontFamily, TextAlign, TextStyle};
pub use adler_wayland::{
    Edges, GlassRole, Key, KeyboardMode, Keysym, Layer, LayerOptions, Modifiers, Role, SurfaceId,
    Wake, Window, syms,
};
pub use app::{App, AppOptions, Event};
pub use feed::{Feed, Update};
pub use script::run_script;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
