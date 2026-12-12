mod app;

pub use adler_scene::{Border, Color, Element, Node, Scene, Visual, taffy};
pub use adler_text::TextStyle;
pub use app::{App, AppOptions};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
