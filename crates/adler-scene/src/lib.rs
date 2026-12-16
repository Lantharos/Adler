mod color;
mod damage;
mod display;
mod element;
mod image;
mod interaction;
mod layer;
mod motion;
mod paint;
mod pointer;
mod popup;
mod region;
mod scene;
mod structure;
mod typography;

pub use adler_text::{FontFamily, TextAlign};
pub use color::Color;
pub use display::{
    Batch, BatchKind, DisplayList, GlassArea, GlyphQuad, ImageQuad, PreviewArea, Quad, Rounding,
};
pub use image::{Fit, Image};
pub use layer::{LayerPlacement, Level};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub use element::{Border, Element, Listen, Picture, Transform, Variants, Visual};
pub use motion::{Motion, Spring};
pub use pointer::PointerEvent;
pub use popup::{Align, Popup, PopupPlacement, Side};
pub use region::Region;
pub use scene::{Node, Scene};
pub use taffy;
pub use typography::Typography;
