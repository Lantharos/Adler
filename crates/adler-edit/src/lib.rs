//! Documents of any length, and the view that people edit them in.

mod document;
mod find;
mod marks;
mod writing;

pub use document::{Caret, Document, DocumentState, Edit, Indent, Manners, Splice, Text};
pub use find::Query;
pub use marks::{Found, Highlighter};
pub use writing::Command;
