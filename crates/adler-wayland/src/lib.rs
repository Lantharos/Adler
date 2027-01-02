mod activation;
mod idle;
mod inhibit;
mod input;
mod input_mode;
mod motion;
mod output;
mod overlap;
mod semantics;
mod shortcuts;
mod sources;
mod state;
mod surface;
mod toplevels;
mod window;

pub use activation::LostApp;
pub use input::pointing::swipes::{SwipeEvent, SwipePhase};
pub use input::text::{Composed, TextField};
pub use input::transfer::give::{DRAG_ICON_PIXELS, ReadText};
pub use input::{
    Asker, CursorShape, DropKind, InputEvent, Key, Modifiers, Offered, Pen, PointerButton,
};
pub use input_mode::InputMode;
pub use kbvm::{Keysym, syms};
pub use motion::Motion;
pub use output::OutputInfo;
pub use shortcuts::{LockKeys, ShortcutEvent, ShortcutOptions, ShortcutPhase};
pub use sources::{EngineName, InputProperty, InputSource, ListedSources, PropertyKind};
pub use surface::glass::{
    DropSide, GlassArea, GlassDrop, GlassLens, GlassMaterial, GlassRole, GlassScheme,
};
pub use surface::pane::{Frame, SurfaceId};
pub use surface::picture::PointerPicture;
pub use surface::present::Dmabuf;
pub use surface::previews::PreviewArea;
pub use surface::role::popup::{Direction, PopupPosition};
pub use surface::role::{Edges, KeyboardMode, Layer, LayerOptions, Placement, Role};
pub use toplevels::{IconImage, Peek, Place, Toplevel, WindowIcon, WindowState};
pub use window::{Changes, Wake, Window, WindowOptions};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
