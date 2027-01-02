mod carets;
mod change;
mod folds;
mod handle;
mod history;
mod inner;
mod state;
#[cfg(test)]
mod tests;
mod text;

pub use carets::Caret;
pub(crate) use carets::Carets;
pub(crate) use change::Moves;
pub use change::{Edit, Splice};
pub(crate) use folds::Folds;
pub use handle::Document;
pub(crate) use handle::WeakDocument;
pub(crate) use history::Kind;
pub(crate) use inner::{Composing, Inner};
pub use state::{DocumentState, Indent, Manners};
pub use text::Text;
