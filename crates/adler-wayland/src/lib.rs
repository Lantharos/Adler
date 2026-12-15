mod activation;
mod idle;
mod input;
mod output;
mod shortcuts;
mod sources;
mod state;
mod surface;
mod toplevels;
mod window;

pub use input::give::DragIcon;
pub use input::{CursorShape, InputEvent, Key, Modifiers, PointerButton};
pub use kbvm::{Keysym, syms};
pub use output::OutputInfo;
pub use shortcuts::{LockKeys, ShortcutEvent, ShortcutOptions, ShortcutPhase};
pub use sources::{EngineName, InputProperty, InputSource, ListedSources, PropertyKind};
pub use surface::glass::{GlassArea, GlassMaterial};
pub use surface::pane::{Frame, SurfaceId};
pub use surface::popup::{Direction, PopupPosition};
pub use surface::present::Dmabuf;
pub use surface::previews::PreviewArea;
pub use surface::role::{Edges, KeyboardMode, Layer, LayerOptions, Placement, Role};
pub use toplevels::{IconImage, Toplevel, WindowIcon, WindowState};
pub use window::{Changes, Wake, Window, WindowOptions};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
