mod state;
mod window;

pub use window::{Changes, Window, WindowOptions};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
