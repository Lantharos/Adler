//! What typing and the keys of an editor do to a document.

mod brackets;
mod command;
mod folding;
mod indent;
mod lines;
mod typing;
mod words;

pub use command::Command;
pub(crate) use indent::found_indent;
