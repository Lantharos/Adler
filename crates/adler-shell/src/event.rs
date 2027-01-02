use adler_scene::{Inked, Node, PointerEvent, ReadPlace};
use adler_wayland::{
    Asker, Composed, Key, LockKeys, Modifiers, Motion, Role, ShortcutEvent, SwipeEvent,
};

pub enum Event {
    Pointer(PointerEvent),
    Inked(Node, Inked),
    FileSelection(bool),
    Pasted(Asker, String, String),
    TextDropped(Node, String, [f32; 2], bool),
    Composed(Composed),
    Files(Node, Vec<String>, [f32; 2], bool),
    /// A screen reader selects text, and puts other text in its place.
    SelectText(Node, [ReadPlace; 2]),
    ReplaceText(Node, String),
    Dismissed(Node),
    ParentPress(Node, Option<Node>),
    SheetColor(Node, [u32; 3]),
    Blur(Node),
    Focus(Node),
    Key(Key),
    KeyReleased(Key),
    Toplevels,
    Screen,
    Outputs,
    Scroll([f32; 2]),
    Ready(usize),
    Due,
    Shortcut(ShortcutEvent),
    LockKeys(LockKeys),
    Idle(u32, bool),
    Overlap(u32, Vec<[i32; 4]>),
    InputSources,
    InputMode,
    Displays(bool),
    WindowFocus(bool),
    WindowShown(bool),
    Modifiers(Modifiers),
    Workspaces(u32, u32),
    BoardNote(u32, i32, i32),
    WorkspacePointed(u32, u32),
    Swipe(SwipeEvent),
    Motion(Motion),
    /// Portals call the window something else from now on.
    PortalParent,
}

impl Event {
    /// The event itself when it says how things are from now on, which an interface that starts later
    /// has to hear too.
    #[cfg(debug_assertions)]
    pub(crate) fn lasting(&self) -> Option<Self> {
        Some(match *self {
            Self::FileSelection(available) => Self::FileSelection(available),
            Self::LockKeys(locks) => Self::LockKeys(locks),
            Self::Displays(on) => Self::Displays(on),
            Self::WindowFocus(focused) => Self::WindowFocus(focused),
            Self::WindowShown(shown) => Self::WindowShown(shown),
            Self::Workspaces(count, active) => Self::Workspaces(count, active),
            Self::Motion(motion) => Self::Motion(motion),
            Self::Toplevels => Self::Toplevels,
            Self::Screen => Self::Screen,
            Self::Outputs => Self::Outputs,
            Self::InputSources => Self::InputSources,
            Self::InputMode => Self::InputMode,
            _ => return None,
        })
    }
}

pub struct AppOptions {
    pub role: Role,
    pub width: u32,
    pub height: u32,
    pub list_toplevels: bool,
    pub reopen_lost: bool,
}
