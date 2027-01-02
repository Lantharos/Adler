//! What a script does to the scene, which it says in batches.

mod apply;
mod decode;

use adler_scene::{
    Color, Fit, GraphView, GridView, InkTool, LayerPlacement, Listen, Node, PopupPlacement, Scene,
    ScreenView,
};

use crate::editor::EditorProps;
use crate::props::{Props, RichText};

pub(crate) use decode::decode;

pub(crate) enum Op {
    Create(u32),
    Style(u32, Box<Props>),
    Text(u32, String),
    RichText(u32, Box<RichText>),
    Selectable(u32, Color),
    SelectAll(u32),
    Append(u32, u32),
    Insert(u32, u32, u32),
    Remove(u32),
    Mount(u32),
    Listen(u32, Listen),
    Accessibility(u32, adler_scene::Accessibility),
    Image(u32, String, Fit, Option<Color>, bool),
    Represent(u32, u32),
    Popup(u32, PopupPlacement),
    Decoration(u32, u32),
    Sheet(u32, u32, u32),
    Cover(u32, u32),
    Preview(u32, u32),
    Layer(u32, LayerPlacement),
    Ink(u32, Option<InkTool>),
    ShowInk(u32, Vec<u32>, bool),
    Grid(u32, GridView),
    Graph(u32, GraphView),
    Screen(u32, ScreenView),
    Editor(u32, Box<EditorProps>),
    /// Whether an editor gets what is typed, and whether its caret may blink.
    FocusEditor(u32, bool, bool),
    Focus(u32, u32, Option<Color>),
    Square(bool),
    Reshape,
}

#[derive(Default)]
pub(crate) struct Pending(pub(crate) Vec<Op>);

#[derive(Clone, Copy)]
pub(crate) enum Detached {
    Decoration(u32),
    Sheet(u32, u32),
    Cover(u32),
    Layer(LayerPlacement),
}

impl Detached {
    pub(crate) fn attach(self, scene: &mut Scene, node: Node, id: u32) {
        match self {
            Self::Decoration(toplevel) => scene.add_decoration(node, toplevel),
            Self::Sheet(toplevel, top) => scene.add_sheet(node, toplevel, top),
            Self::Cover(output) => scene.add_cover(node, output),
            Self::Layer(placement) => scene.place_layer(node, id, placement),
        }
    }
}
