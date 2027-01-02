//! What Adler draws: a tree of nodes with their layout, looks, motion and input, and the display
//! lists they turn into.

mod drawing;
mod element;
mod graph;
mod grid;
mod ink;
mod input;
mod motion;
mod paint;
mod pictures;
mod scene;
mod screen;

pub use adler_text::{
    AtlasGlyph, CellLook, ColorGlyph, Decoration, Flow, FlowMetrics, FlowPlace, FontFamily, Fonts,
    GlyphAtlas, Ink, Rasterized, TextAlign, TextSpan, TextStyle, TextSystem, Truncate, family,
};
pub use drawing::{Drawing, MOST_READ, Read, ReadPlace, ReadRun, Room, Sketch};
pub use element::{
    Border, Color, Element, Listen, Shadow, Transform, Typography, Variants, Visual,
};
pub use graph::{GraphLine, GraphView};
pub use grid::{
    GridCaret, GridCell, GridCursor, GridCursorShape, GridFit, GridLayer, GridLine, GridPicture,
    GridRow, GridUpdate, GridView,
};
pub use ink::{Canvas, InkStyle, InkTool, Inked, Pen, Sample, Stroke, WeakCanvas};
pub use input::{Button, Dragged, PointerAction, PointerEvent};
pub use motion::{Jump, MorphEdge, Motion, Spring};
pub use paint::{
    Batch, BatchKind, Curve, DisplayList, GlassArea, GlassDrop, GlassMaterial, GlassScheme,
    GlyphQuad, ImageQuad, LensArea, PopupJoin, PreviewArea, Quad, Region, Rounding,
};
pub use pictures::{Fit, Image, Picture, Pictures, Source};
pub use scene::read_place;
pub use scene::{
    Accessibility, AccessibleTree, Align, FluidTarget, LayerKeyboard, LayerPlacement, Level, Node,
    Popup, PopupPlacement, Scene, Side,
};
pub use screen::{
    ScreenBuffer, ScreenMemory, ScreenPicture, ScreenPlane, ScreenView, ShownScreen,
    WeakScreenBuffer,
};
pub use taffy;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
