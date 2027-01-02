use adler_edit::{Selection, read_field};
use adler_scene::Read;
use std::sync::Arc;

use crate::deliveries::Call;

pub struct Toplevel<'a> {
    pub id: u32,
    pub identifier: &'a str,
    pub title: &'a str,
    pub app_id: &'a str,
    pub activated: bool,
    pub minimized: bool,
    pub decorated: bool,
    pub maximized: bool,
    pub always_on_top: bool,
    pub urgent: bool,
    pub x11: bool,
    pub enlarged: bool,
    pub output: Option<u32>,
    pub fullscreen: bool,
    pub game: bool,
    pub not_responding: bool,
    pub sticky: bool,
    pub workspace: Option<u32>,
    pub displays: u32,
    pub work_area: Option<[i32; 4]>,
    pub tileable: bool,
    pub interaction: Option<[i32; 7]>,
    pub icon_name: Option<&'a str>,
    pub icon_pixels: Option<(u32, &'a Arc<[u8]>)>,
    pub place: Option<(u32, [i32; 4])>,
    pub pid: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Activate(u32),
    Minimize(u32),
    SetMaximized(u32, bool),
    SetAlwaysOnTop(u32, bool),
    Close(u32),
    Wait(u32),
    ForceQuit(u32),
    Arrange(u32, u32, [i32; 4]),
    MoveToWorkspace(u32, u32),
    SetSticky(u32, bool),
    MoveToDisplay(u32, u32),
    ActivateWorkspace(u32),
    StepWorkspace(i32),
    SlideWorkspaces(f32),
    SettleWorkspaces(u32, f32),
    HoldSwipe {
        id: u32,
        fingers: u32,
        vertical: bool,
    },
    ReleaseSwipe(u32),
    MoveWindow,
    MinimizeWindow,
    HideWindow,
    ToggleMaximizeWindow,
    Post(String, String),
    Command(Call),
    Keep(String),
    BindShortcut {
        id: u32,
        accelerator: String,
        unmaskable: bool,
        lock_screen: bool,
        repeats: bool,
    },
    ConsumeHeld(u32, u32),
    UnbindShortcut(u32),
    InhibitShortcuts(bool),
    WatchIdle {
        id: u32,
        milliseconds: u32,
    },
    UnwatchIdle(u32),
    WatchOverlap {
        id: u32,
        output: u32,
        area: [i32; 4],
    },
    UnwatchOverlap(u32),
    Peek(u32),
    Launch {
        app_id: String,
        action: Option<String>,
        uris: Vec<String>,
    },
    Open(String),
    Run(Vec<String>),
    RevealSession,
    FocusLayer(u32),
    ActivateInputSource(usize),
    ActivateInputProperty(String, bool),
    Layer(Option<LayerSize>),
    GiveFiles(Vec<String>, Option<String>),
    CopyFile(String, String),
    CopyText(String),
    CopyFiles(Vec<String>, bool),
    Paste(u32, bool),
    EditText(Option<EditedText>),
    /// Puts text from the clipboard in a document, by its number.
    PasteText(u32),
    /// Puts the text in a document that was selected last, in whichever app.
    PasteSelected(u32),
    /// Makes this what a middle click pastes.
    OfferSelected(Selection),
    /// Lets someone drag text to where they want it.
    GiveText(Selection),
    ForgetImage(String),
    Cursor(Cursor),
    RefreshHover,
    RelistToplevels,
    MeasureToplevels,
}

/// The text field that has the keyboard. Positions count UTF-16 units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditedText {
    /// The view drawn as the caret.
    pub node: u32,
    pub text: String,
    pub caret: usize,
    pub anchor: usize,
    pub secret: bool,
}

impl EditedText {
    /// What it tells a screen reader.
    pub fn read(&self) -> Read {
        read_field(&self.text, self.caret, self.anchor)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Default,
    Text,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerSize {
    pub width: u32,
    pub height: u32,
    pub exclusive_zone: i32,
    pub margin: [i32; 4],
}

#[derive(Default)]
pub(crate) struct Requests(pub(crate) Vec<Request>);

pub(crate) const DIRECTIONS: [(&str, u32); 4] = [("up", 1), ("down", 2), ("left", 4), ("right", 8)];

pub(crate) fn decode_request(action: &str, id: u32) -> Option<Request> {
    if let Some((mode, area)) = action.split_once(':')
        && matches!(mode, "snap" | "tile")
    {
        let mut values = area.split(',').map(str::parse::<i32>);
        let rect = [
            values.next()?.ok()?,
            values.next()?.ok()?,
            values.next()?.ok()?,
            values.next()?.ok()?,
        ];
        return values.next().is_none().then_some(Request::Arrange(
            id,
            if mode == "snap" { 2 } else { 3 },
            rect,
        ));
    }
    if let Some(index) = action.strip_prefix("workspace:") {
        return index
            .parse()
            .ok()
            .map(|index| Request::MoveToWorkspace(id, index));
    }
    if let Some(name) = action.strip_prefix("display:") {
        return DIRECTIONS
            .iter()
            .find(|(known, _)| *known == name)
            .map(|&(_, direction)| Request::MoveToDisplay(id, direction));
    }
    match action {
        "move" => Some(Request::Arrange(id, 0, [0; 4])),
        "resize" => Some(Request::Arrange(id, 1, [0; 4])),
        "float" => Some(Request::Arrange(id, 4, [0; 4])),
        "park" => Some(Request::Arrange(id, 5, [0; 4])),
        "activate" => Some(Request::Activate(id)),
        "minimize" => Some(Request::Minimize(id)),
        "maximize" => Some(Request::SetMaximized(id, true)),
        "unmaximize" => Some(Request::SetMaximized(id, false)),
        "alwaysOnTop" => Some(Request::SetAlwaysOnTop(id, true)),
        "notAlwaysOnTop" => Some(Request::SetAlwaysOnTop(id, false)),
        "close" => Some(Request::Close(id)),
        "wait" => Some(Request::Wait(id)),
        "forceQuit" => Some(Request::ForceQuit(id)),
        "sticky" => Some(Request::SetSticky(id, true)),
        "notSticky" => Some(Request::SetSticky(id, false)),
        _ => None,
    }
}
