mod atlas;
mod buffer;
mod draw;
mod driver;
mod frame;
mod gpu;
mod pipelines;
mod present;
mod render_node;
mod renderer;
mod textures;

pub use present::{NewTarget, TargetPlane};
pub use renderer::{Presentation, Renderer, Slot};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
