use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use adler_apps::AppChanges;
use adler_scene::{Color, Fit, Image, Node, Picture, Scene};

const SVG_SIZE: u32 = 256;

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
    ToggleMaximized(u32),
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
    Post(String, String),
    BindShortcut {
        id: u32,
        accelerator: String,
        unmaskable: bool,
        lock_screen: bool,
        repeats: bool,
    },
    ConsumeHeld(u32, u32),
    UnbindShortcut(u32),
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
    ForgetImage(String),
    Cursor(Cursor),
    RelistToplevels,
    MeasureToplevels,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Default,
    Text,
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

const MAX_LOADED_IMAGES: usize = 512;
const MAX_CACHED_ICONS: usize = 512;

#[derive(Default)]
pub(crate) struct Images {
    loaded: HashMap<String, Option<Image>>,
    icons: HashMap<Node, (String, Fit, Option<Color>)>,
    window_icons: HashMap<u32, (Arc<[u8]>, String)>,
    icon_names: HashMap<String, Option<String>>,
}

impl Images {
    pub(crate) fn window_icon(&mut self, toplevel: &Toplevel) -> String {
        if let Some(name) = toplevel.icon_name {
            if !self.icon_names.contains_key(name) {
                if self.icon_names.len() >= MAX_CACHED_ICONS {
                    self.icon_names.clear();
                }
                let resolved =
                    crate::find_icon(name, None).map(|path| path.to_string_lossy().into_owned());
                self.icon_names.insert(name.to_owned(), resolved);
            }
            if let Some(path) = self.icon_names[name].as_ref() {
                if let Some((_, stale)) = self.window_icons.remove(&toplevel.id) {
                    self.loaded.remove(&stale);
                }
                return path.clone();
            }
        }
        let Some((size, pixels)) = toplevel.icon_pixels else {
            if let Some((_, stale)) = self.window_icons.remove(&toplevel.id) {
                self.loaded.remove(&stale);
            }
            return String::new();
        };
        if size == 0 {
            return String::new();
        }
        if let Some((known, source)) = self.window_icons.get(&toplevel.id)
            && Arc::ptr_eq(known, pixels)
        {
            return source.clone();
        }
        let image = Image::from_premultiplied_arc(size, size, pixels.clone());
        let source = format!("window-icon:{}", image.id);
        self.loaded.insert(source.clone(), Some(image));
        if let Some((_, stale)) = self
            .window_icons
            .insert(toplevel.id, (pixels.clone(), source.clone()))
        {
            self.loaded.remove(&stale);
        }
        source
    }

    pub(crate) fn forget_window_icons(&mut self, open: &[Toplevel]) {
        let loaded = &mut self.loaded;
        self.window_icons.retain(|id, (_, source)| {
            let kept = open.iter().any(|toplevel| toplevel.id == *id);
            if !kept {
                loaded.remove(source);
            }
            kept
        });
    }

    pub(crate) fn forget(&mut self, source: &str) {
        self.loaded.remove(source);
    }

    pub(crate) fn load(&mut self, source: &str) -> Option<Image> {
        if let Some(cached) = self.loaded.get(source) {
            return cached.clone();
        }
        if self.loaded.len() >= MAX_LOADED_IMAGES {
            self.loaded.retain(|key, _| key.starts_with("window-icon:"));
        }
        let loaded = match open(source) {
            Ok(image) => Some(image),
            Err(error) => {
                eprintln!("adler: couldn't load an image: {error}");
                None
            }
        };
        self.loaded.insert(source.to_owned(), loaded.clone());
        loaded
    }

    pub(crate) fn removed(&mut self, node: Node) {
        self.icons.remove(&node);
    }

    pub(crate) fn refresh(&mut self, scene: &mut Scene, changes: &AppChanges) -> bool {
        let before = self.icon_names.len();
        self.icon_names.retain(|name, resolved| {
            !(changes.changed_icon(name) || changes.retry_missing() && resolved.is_none())
        });
        let changed = |source: &str| changes.changed_path(Path::new(source));
        let reload: Vec<_> = self
            .icons
            .iter()
            .filter(|(_, (source, _, _))| {
                changed(source)
                    || changes.retry_missing() && matches!(self.loaded.get(source), Some(None))
            })
            .map(|(&node, picture)| (node, picture.clone()))
            .collect();
        self.loaded.retain(|source, image| {
            !(app_image(source) && (changed(source) || changes.retry_missing() && image.is_none()))
        });
        for (node, (source, fit, tint)) in reload {
            if Path::new(&source).is_file() {
                self.apply(scene, node, source, fit, tint);
            } else {
                scene.set_image(node, None);
            }
        }
        before != self.icon_names.len()
    }

    pub(crate) fn apply(
        &mut self,
        scene: &mut Scene,
        node: Node,
        source: String,
        fit: Fit,
        tint: Option<Color>,
    ) {
        let picture = (!source.is_empty())
            .then(|| self.load(&source))
            .flatten()
            .map(|image| Picture { image, fit, tint });
        if app_image(&source) {
            self.icons.insert(node, (source, fit, tint));
        } else {
            self.icons.remove(&node);
        }
        scene.set_image(node, picture);
    }
}

fn app_image(source: &str) -> bool {
    source.starts_with('/') && (source.contains("/icons/hicolor/") || source.contains("/pixmaps/"))
}

fn open(source: &str) -> Result<Image, adler_scene::Error> {
    if source.starts_with("<svg") {
        Image::svg(source.as_bytes(), SVG_SIZE)
    } else {
        Image::open(Path::new(source), SVG_SIZE)
    }
}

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
        "maximize" => Some(Request::ToggleMaximized(id)),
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
