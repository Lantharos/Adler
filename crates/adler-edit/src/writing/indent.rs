use std::collections::HashMap;

use super::typing::Change;
use crate::document::{Edit, Indent, Inner, Kind, Text};

const SAMPLE_LINES: usize = 4000;
const WIDTHS: [u8; 5] = [2, 4, 8, 3, 6];

/// What a text is indented with, as far as its first lines tell.
pub(crate) fn found_indent(text: &Text) -> Option<Indent> {
    let (mut tabbed, mut spaced, mut previous) = (0, 0, 0);
    let mut steps: HashMap<usize, usize> = HashMap::new();
    for line in (0..text.lines().min(SAMPLE_LINES)).filter(|&line| !text.is_blank(line)) {
        let indent = text.indent(line);
        if indent.starts_with('\t') {
            tabbed += 1;
            continue;
        }
        let spaces = indent.bytes().take_while(|&byte| byte == b' ').count();
        spaced += usize::from(spaces > 0);
        let step = spaces.abs_diff(previous);
        if step > 1 {
            *steps.entry(step).or_default() += 1;
        }
        previous = spaces;
    }
    if tabbed > spaced {
        return Some(Indent::Tabs);
    }
    let often = |width: u8| steps.get(&usize::from(width)).copied().unwrap_or(0);
    let most = WIDTHS.into_iter().reduce(|best, width| {
        if often(width) > often(best) {
            width
        } else {
            best
        }
    })?;
    (often(most) > 0).then_some(Indent::Spaces(most))
}

/// How many columns an indent is wide.
pub(super) fn columns(indent: &str, tab: usize) -> usize {
    indent.bytes().fold(0, |at, byte| match byte {
        b'\t' => at + tab - at % tab,
        _ => at + 1,
    })
}

impl Inner {
    fn tab_width(&self) -> usize {
        usize::from(self.manners.tab_width.max(1))
    }

    pub(super) fn columns_of(&self, line: usize) -> usize {
        columns(&self.text.indent(line), self.tab_width())
    }

    fn unit(&self) -> String {
        match self.manners.indent {
            Some(Indent::Spaces(width)) => " ".repeat(width.into()),
            Some(Indent::Tabs) => "\t".into(),
            None => String::new(),
        }
    }

    /// How many spaces an indent is, where it is spaces.
    pub(super) fn indent_width(&self) -> Option<usize> {
        match self.manners.indent {
            Some(Indent::Spaces(width)) => Some(usize::from(width.max(1))),
            _ => None,
        }
    }

    /// Starts a line that is indented like the one before, and further after an opening bracket.
    pub(super) fn new_line(&mut self) {
        let unit = self.unit();
        let indents = self.manners.indent.is_some();
        self.end_step();
        self.change(Kind::Type, |text, caret| {
            if !indents {
                return Change::put(caret.range(), "\n");
            }
            let line = text.line_at(caret.start());
            let mut indent = text.indent(line);
            indent.truncate(caret.start() - text.line_start(line));
            let opens = text
                .char_before(caret.start())
                .filter(|before| "([{".contains(*before));
            let closes = text
                .char_after(caret.end())
                .filter(|after| ")]}".contains(*after));
            let more = if opens.is_some() { &*unit } else { "" };
            let mut change = Change::put(caret.range(), format!("\n{indent}{more}"));
            if opens.is_some() && closes.is_some() {
                change.text += &format!("\n{indent}");
            }
            change
        });
    }

    /// Takes one indent off a line that so far has only the closing bracket just typed, so that it
    /// lines up with what it closes.
    pub(super) fn align_closing(&mut self) {
        if self.manners.indent.is_none() || self.carets.all().len() > 1 {
            return;
        }
        let at = self.carets.main().head;
        let line = self.text.line_at(at);
        let indent = self.text.indent(line);
        if indent.is_empty() || self.text.line_start(line) + indent.len() + 1 != at {
            return;
        }
        let Some(opening) = self.other(at - 1) else {
            return;
        };
        let wanted = self.text.indent(self.text.line_at(opening));
        if wanted != indent {
            let start = self.text.line_start(line);
            self.edit(
                Kind::Type,
                vec![Edit::new(start..start + indent.len(), wanted)],
                None,
            );
        }
    }

    pub(super) fn tab(&mut self) {
        let spans_lines = self
            .carets
            .all()
            .iter()
            .any(|caret| self.text.line_at(caret.start()) != self.text.line_at(caret.end()));
        if spans_lines {
            return self.indent();
        }
        let (unit, width, tab) = (self.unit(), self.indent_width(), self.tab_width());
        self.change(Kind::Type, |text, caret| {
            let Some(width) = width else {
                return Change::put(caret.range(), unit.clone());
            };
            let start = text.line_start(text.line_at(caret.start()));
            let before = if caret.start() - start < 4096 {
                columns(&text.slice(start..caret.start()), tab)
            } else {
                0
            };
            Change::put(caret.range(), " ".repeat(width - before % width))
        });
    }

    pub(super) fn indent(&mut self) {
        let unit = self.unit();
        let edits = self
            .touched_lines()
            .into_iter()
            .filter(|&line| !self.text.is_blank(line))
            .map(|line| {
                let start = self.text.line_start(line);
                Edit::new(start..start, unit.clone())
            })
            .collect();
        self.edit(Kind::Replace, edits, None);
    }

    pub(super) fn outdent(&mut self) {
        let width = self.indent_width().unwrap_or(self.tab_width());
        let edits = self
            .touched_lines()
            .into_iter()
            .map(|line| {
                let indent = self.text.indent(line);
                let less = if indent.starts_with('\t') {
                    1
                } else {
                    indent
                        .bytes()
                        .take(width)
                        .take_while(|&byte| byte == b' ')
                        .count()
                };
                let start = self.text.line_start(line);
                Edit::new(start..start + less, "")
            })
            .collect();
        self.edit(Kind::Replace, edits, None);
    }
}
