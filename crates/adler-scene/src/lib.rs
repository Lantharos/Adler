mod accessibility;
pub use accessibility::{Accessibility, AccessibleTree};
mod buttons;
mod color;
mod damage;
mod display;
mod element;
mod focus;
mod graph;
mod grid;
mod ink;
mod interaction;
mod layer;
mod motion;
mod paint;
mod pictures;
mod pointer;
mod popup;
mod region;
mod scene;
mod screen;
mod selection;
mod structure;
mod typography;

pub use adler_text::{
    CellLook, Decoration, FontFamily, Fonts, Ink, TextAlign, TextSpan, TextSystem, Truncate, family,
};
pub use color::Color;
pub use display::{
    Batch, BatchKind, Curve, DisplayList, GlassArea, GlassDrop, GlassMaterial, GlassScheme,
    GlyphQuad, ImageQuad, LensArea, PopupJoin, PreviewArea, Quad, Rounding,
};
pub use graph::{GraphLine, GraphView};
pub use grid::{
    GridCaret, GridCell, GridCursor, GridCursorShape, GridFit, GridLayer, GridLine, GridPicture,
    GridRow, GridUpdate, GridView,
};
pub use ink::{Canvas, InkStyle, InkTool, Inked, Pen, Sample, Stroke, WeakCanvas};
pub use layer::{LayerKeyboard, LayerPlacement, Level};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub use buttons::{Button, PointerAction};
pub use element::{Border, Element, Listen, Transform, Variants, Visual};
pub use motion::{Jump, MorphEdge, Motion, Spring};
pub use pictures::{Fit, Image, Picture, Pictures, Source};
pub use pointer::PointerEvent;
pub use popup::{Align, FluidTarget, Popup, PopupPlacement, Side};
pub use region::Region;
pub use scene::{Node, Scene};
pub use screen::{
    ScreenBuffer, ScreenMemory, ScreenPicture, ScreenPlane, ScreenView, ShownScreen,
    WeakScreenBuffer,
};
pub use taffy;
pub use typography::{Shadow, Typography};
