//! Searching, which goes on next to the editing.

mod matcher;
mod search;
mod steps;

pub(crate) use matcher::Matcher;
pub use matcher::Query;
pub(crate) use search::Search;
