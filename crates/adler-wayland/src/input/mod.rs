pub(crate) mod agent;
mod compose;
pub(crate) mod copy;
pub(crate) mod drop;
pub(crate) mod give;
pub(crate) mod keyboard;
pub(crate) mod scroll;
pub(crate) mod seat;
pub(crate) mod selection;
pub(crate) mod swipes;
pub(crate) mod tablet;
pub(crate) mod text;
pub(crate) mod touch;

use kbvm::Keysym;

use crate::surface::pane::SurfaceId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
    Back,
    Forward,
    Other(u32),
}

impl PointerButton {
    pub(crate) fn from_evdev(code: u32) -> Self {
        match code {
            0x110 => Self::Primary,
            0x111 => Self::Secondary,
            0x112 => Self::Middle,
            0x113 | 0x116 => Self::Back,
            0x114 | 0x115 => Self::Forward,
            other => Self::Other(other),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub logo: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub agent: bool,
    /// Which key it is on the keyboard, whatever the layout, as the kernel numbers them.
    pub code: u32,
    pub keysym: Keysym,
    /// What the key types without any modifiers.
    pub base: Option<char>,
    pub text: Option<String>,
    pub modifiers: Modifiers,
    pub repeat: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub pressure: f32,
    pub eraser: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum InputEvent {
    Pen(Option<Pen>),
    PointerMoved {
        surface: SurfaceId,
        x: f32,
        y: f32,
    },
    PointerLeft,
    PopupDone(SurfaceId),
    PointerButton {
        button: PointerButton,
        pressed: bool,
    },
    TouchHeld,
    Scroll {
        wheel: bool,
        dx: f32,
        dy: f32,
    },
    KeyPressed(Key),
    KeyReleased(Key),
    Modifiers(Modifiers),
    WindowMenu {
        surface: SurfaceId,
        x: f32,
        y: f32,
    },
    DropMoved {
        surface: SurfaceId,
        x: f32,
        y: f32,
    },
    DropLeft,
    FileSelection(bool),
    Pasted(u32, String, String),
    Composed(text::Composed),
    FilesDropped(Vec<String>, bool),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    #[default]
    Default,
    Text,
    Grab,
    Grabbing,
    ColumnResize,
    RowResize,
    Pointer,
    Crosshair,
    Hidden,
    Move,
    NorthResize,
    SouthResize,
    EastResize,
    WestResize,
    NorthEastResize,
    NorthWestResize,
    SouthEastResize,
    SouthWestResize,
}
