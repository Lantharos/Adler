use serde::Serialize;

use super::inner::Inner;

/// Up to here the characters before the caret are counted as people see them.
const COUNTED: usize = 4096;

/// What one press of Tab puts in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indent {
    Tabs,
    Spaces(u8),
}

/// How a document behaves while someone writes in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manners {
    /// How many columns a tab is wide.
    pub tab_width: u8,
    /// What Tab and a new line after a bracket put in. Without it Tab is left to the interface.
    pub indent: Option<Indent>,
    /// Closes brackets and quotes as they are typed.
    pub close_brackets: bool,
    /// What starts a comment that goes on to the end of its line.
    pub comment: Option<String>,
    pub read_only: bool,
}

impl Default for Manners {
    fn default() -> Self {
        Self {
            tab_width: 4,
            indent: None,
            close_brackets: false,
            comment: None,
            read_only: false,
        }
    }
}

/// What an interface shows about a document besides its text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentState {
    /// Goes up with every edit.
    pub revision: u64,
    /// Whether it changed since it was opened or last marked as saved.
    pub changed: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// How long it is, in the units JavaScript counts text in.
    pub length: usize,
    pub lines: usize,
    /// Where the main caret is, counted from one.
    pub line: usize,
    pub column: usize,
    pub carets: usize,
    /// How much is selected, in the units JavaScript counts text in.
    pub selected: usize,
    /// How often what is searched for was found so far.
    pub matches: usize,
    /// Which of them is selected, counted from one, or zero.
    pub current_match: usize,
    /// Whether the search is still going on.
    pub searching: bool,
    /// Whether what is searched for isn't a pattern.
    pub bad_pattern: bool,
}

impl Inner {
    pub(crate) fn state(&self) -> DocumentState {
        let (text, main) = (&self.text, self.carets.main());
        let line = text.line_at(main.head);
        let start = text.line_start(line);
        let column = if main.head - start <= COUNTED {
            text.0.byte_slice(start..main.head).graphemes().count()
        } else {
            text.units(main.head) - text.units(start)
        };
        let found = self.search.state(main.range());
        DocumentState {
            revision: self.revision,
            changed: !self.is_saved(),
            can_undo: self.can_undo(),
            can_redo: self.can_redo(),
            length: text.0.utf16_len(),
            lines: text.lines(),
            line: line + 1,
            column: column + 1,
            carets: self.carets.all().len(),
            selected: self
                .carets
                .all()
                .iter()
                .map(|caret| text.units(caret.end()) - text.units(caret.start()))
                .sum(),
            matches: found.count,
            current_match: found.current,
            searching: found.searching,
            bad_pattern: found.bad_pattern,
        }
    }
}
