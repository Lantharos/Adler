mod color;
mod damage;
mod display;
mod element;
mod image;
mod interaction;
mod paint;
mod region;
mod scene;
mod structure;
mod typography;

pub use adler_text::TextAlign;
pub use color::Color;
pub use display::{Batch, BatchKind, DisplayList, GlassArea, GlyphQuad, ImageQuad, Quad};
pub use image::{Fit, Image};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub use element::{Border, Element, Visual};
pub use region::Region;
pub use scene::{Node, Scene};
pub use taffy;
pub use typography::Typography;
