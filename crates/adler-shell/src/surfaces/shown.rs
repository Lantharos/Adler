use adler_scene::{LayerPlacement, Node};
use adler_wayland::PopupPosition;

/// What a surface is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Main,
    Popup,
    Decoration,
    Cover,
    Layer,
    Sheet,
}

/// A surface, and how far its contents got to the screen.
pub(crate) struct Shown {
    pub(crate) root: Node,
    pub(crate) kind: Kind,
    pub(crate) configured: bool,
    pub(crate) presented: bool,
    pub(crate) mapped: bool,
    pub(crate) frame_pending: bool,
    pub(crate) needs_redraw: bool,
    pub(crate) needs_commit: bool,
    pub(crate) position: Option<PopupPosition>,
    pub(crate) popup_input: Option<[i32; 4]>,
    pub(crate) yields: bool,
    pub(crate) layer: Option<LayerPlacement>,
    pub(crate) screens: Vec<u32>,
}

impl Shown {
    pub(crate) fn main(root: Node) -> Self {
        Self::new(root, Kind::Main, None)
    }

    pub(crate) fn popup(root: Node, position: PopupPosition) -> Self {
        Self::new(root, Kind::Popup, Some(position))
    }

    pub(crate) fn decoration(root: Node) -> Self {
        Self::new(root, Kind::Decoration, None)
    }

    pub(crate) fn sheet(root: Node) -> Self {
        Self::new(root, Kind::Sheet, None)
    }

    pub(crate) fn cover(root: Node) -> Self {
        Self::new(root, Kind::Cover, None)
    }

    pub(crate) fn layer(root: Node, placement: LayerPlacement) -> Self {
        Self {
            layer: Some(placement),
            ..Self::new(root, Kind::Layer, None)
        }
    }

    fn new(root: Node, kind: Kind, position: Option<PopupPosition>) -> Self {
        Self {
            root,
            kind,
            configured: false,
            presented: false,
            mapped: false,
            frame_pending: false,
            needs_redraw: true,
            needs_commit: false,
            position,
            popup_input: None,
            yields: false,
            layer: None,
            screens: Vec::new(),
        }
    }
}
