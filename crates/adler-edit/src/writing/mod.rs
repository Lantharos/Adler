//! What typing and the keys of an editor do to a document.

mod brackets;
mod command;
mod composing;
mod folding;
mod indent;
mod lines;
mod taking;
mod typing;
mod words;

pub(crate) use brackets::Pair;
pub use command::Command;
pub use composing::AroundCaret;
pub(crate) use indent::found_indent;
pub use taking::Selection;
pub(crate) use words::is_word;
