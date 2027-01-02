//! A window or desktop surface, the scene in it, and the loop that draws it when something changes.

mod accessibility;
mod app;
mod draw;
mod event;
mod feed;
mod input;
mod screens;
mod script;
mod scroll;
mod submenu;
mod surfaces;
mod tandem;

pub use adler_scene::{
    Accessibility, Align, Border, CellLook, Color, Decoration, Element, Fit, GridCell, GridCursor,
    GridCursorShape, GridLayer, GridLine, GridPicture, GridRow, GridUpdate, Image, InkStyle,
    Listen, Motion, Node, Picture, PointerEvent, PopupPlacement, Region, Sample, Scene,
    ScreenBuffer, ScreenMemory, ScreenPicture, ScreenPlane, Side, Spring, Stroke, Transform,
    Variants, Visual, taffy,
};
pub use adler_script::{
    Call, Delivery, FoundApp, Frame, InstalledApp, Interface, Payload, data_folders, find_app,
    find_icon, installed_apps, interface, report_script_errors, set_launch_environment,
};
pub use adler_text::{FontFamily, TextAlign, TextStyle};
pub use adler_wayland::{
    Edges, GlassRole, Key, KeyboardMode, Keysym, Layer, LayerOptions, Modifiers, Role, SurfaceId,
    Wake, Window, syms,
};
pub use app::App;
pub use event::{AppOptions, Event};
pub use feed::{Ask, Feed, Update};
pub use screens::{ScreenChange, ScreenCursor, ScreenEvent, ScreenUpdate};
pub use script::{run_script, warm_up};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
