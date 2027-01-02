//! Documents of any length, and the view that people edit them in.

mod document;
mod find;
mod marks;
mod view;
mod writing;

pub use document::{Bell, Caret, Document, DocumentState, Edit, Indent, Manners, Splice, Text};
pub use find::Query;
pub use marks::{Found, Highlighter};
pub use view::{
    EditorColors, Hand, Look, Modifiers, Press, Pressed, RunLook, Scrolled, Shape, View,
    field_units, read_field,
};
pub use writing::{AroundCaret, Command, Selection};
