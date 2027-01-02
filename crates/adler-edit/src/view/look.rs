use std::collections::HashMap;

use adler_scene::Color;

/// How one kind of coloured run looks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RunLook {
    pub color: Option<Color>,
    pub weight: Option<f32>,
    pub italic: bool,
}

/// The colors of what isn't text.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EditorColors {
    pub caret: Color,
    pub selection: Color,
    /// Behind the line the caret is in.
    pub line: Color,
    pub number: Color,
    /// The number of the line the caret is in.
    pub current_number: Color,
    pub bracket: Color,
    /// A bracket that nothing closes, and words that are spelled wrong.
    pub wrong: Color,
    pub found: Color,
    pub current_found: Color,
    /// Behind other places with the text that is selected.
    pub same: Color,
    pub placeholder: Color,
    /// Behind the dots that stand for folded lines.
    pub fold: Color,
}

/// What a view of a document shows, and how.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub wrap: bool,
    pub line_numbers: bool,
    /// Lets people fold lines next to their numbers.
    pub folding: bool,
    /// Marks the line the caret is in.
    pub current_line: bool,
    /// Marks the brackets at the caret, and other places with the text that is selected.
    pub marks: bool,
    /// How much of the height may stay empty below the last line, from 0 to 1.
    pub room_below: f32,
    /// What an empty document shows.
    pub placeholder: String,
    pub colors: EditorColors,
    /// The looks of coloured runs, by the names a highlighter gives them.
    pub runs: HashMap<String, RunLook>,
}
