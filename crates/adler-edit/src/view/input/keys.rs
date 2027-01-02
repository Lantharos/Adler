use adler_scene::TextSystem;

use super::motion::Step;
use crate::view::View;
use crate::writing::Command;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// A key that went down.
#[derive(Clone, Copy, Debug)]
pub struct Press<'a> {
    /// Its name as keyboards have it, like `Left`, or the small letter that shortcuts go by.
    pub key: &'a str,
    /// What it types.
    pub text: Option<&'a str>,
    pub held: Modifiers,
}

/// What came of a key or a button that went down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// The view has no use for it.
    Left,
    Taken,
    /// This goes to the clipboard.
    Copy(String),
    /// What is in the clipboard comes here.
    Paste,
    /// What was selected last, in whichever app, comes here.
    PasteSelected,
    /// A menu should open.
    Menu,
}

/// What everyone who writes expects.
fn common(key: &str, held: Modifiers) -> Option<Command> {
    let Modifiers { shift, ctrl, alt } = held;
    Some(match (key, ctrl, alt) {
        ("a", true, false) if !shift => Command::SelectAll,
        ("z", true, false) if shift => Command::Redo,
        ("z", true, false) => Command::Undo,
        ("y", true, false) => Command::Redo,
        ("Return" | "KP_Enter", false, false) => Command::NewLine,
        ("BackSpace", false, false) => Command::EraseBefore,
        ("BackSpace", true, false) if shift => Command::EraseLineBefore,
        ("BackSpace", true, false) => Command::EraseWordBefore,
        ("Delete", false, false) => Command::EraseAfter,
        ("Delete", true, false) if shift => Command::EraseLineAfter,
        ("Delete", true, false) => Command::EraseWordAfter,
        _ => return None,
    })
}

/// What those who write code expect on top.
fn for_code(key: &str, held: Modifiers) -> Option<Command> {
    let Modifiers { shift, ctrl, alt } = held;
    Some(match (key, ctrl, alt) {
        ("ISO_Left_Tab", false, false) => Command::Outdent,
        ("Tab", false, false) if shift => Command::Outdent,
        ("Tab", false, false) => Command::Tab,
        ("bracketleft", true, false) => Command::Outdent,
        ("bracketright", true, false) => Command::Indent,
        ("braceleft", true, false) => Command::Fold,
        ("braceright", true, false) => Command::Unfold,
        ("bracketleft", true, true) => Command::FoldAll,
        ("bracketright", true, true) => Command::UnfoldAll,
        ("slash", true, false) => Command::ToggleComment,
        ("backslash" | "bar", true, false) if shift => Command::OtherBracket,
        ("Up", false, true) if shift => Command::CopyLinesUp,
        ("Up", false, true) => Command::MoveLinesUp,
        ("Down", false, true) if shift => Command::CopyLinesDown,
        ("Down", false, true) => Command::MoveLinesDown,
        ("Return" | "KP_Enter", true, false) if shift => Command::LineAbove,
        ("Return" | "KP_Enter", true, false) => Command::LineBelow,
        ("k", true, false) if shift => Command::DeleteLines,
        ("l", true, false) if shift => Command::SelectSame,
        ("l", true, false) => Command::SelectLine,
        ("d", true, false) if !shift => Command::AddNextSame,
        _ => return None,
    })
}

fn step(key: &str, held: Modifiers) -> Option<Step> {
    if held.alt {
        return None;
    }
    Some(match (key, held.ctrl) {
        ("Left" | "KP_Left", false) => Step::Left,
        ("Left" | "KP_Left", true) => Step::WordLeft,
        ("Right" | "KP_Right", false) => Step::Right,
        ("Right" | "KP_Right", true) => Step::WordRight,
        ("Up" | "KP_Up", false) => Step::Up,
        ("Down" | "KP_Down", false) => Step::Down,
        ("Prior" | "KP_Prior", false) => Step::PageUp,
        ("Next" | "KP_Next", false) => Step::PageDown,
        ("Home" | "KP_Home", false) => Step::RowStart,
        ("Home" | "KP_Home", true) => Step::Start,
        ("End" | "KP_End", false) => Step::RowEnd,
        ("End" | "KP_End", true) => Step::End,
        _ => return None,
    })
}

impl View {
    /// Does what a key is for.
    pub fn press(&mut self, system: &mut TextSystem, press: Press) -> Pressed {
        self.with(system, |view, desk| {
            let Press { key, text, held } = press;
            let inner = &mut *desk.inner;
            if let Some(step) = step(key, held) {
                view.go(desk, step, held.shift);
                return Pressed::Taken;
            }
            let (code, writable) = (inner.manners.indent.is_some(), !inner.manners.read_only);
            if held.ctrl && !held.alt && !held.shift {
                match key {
                    "c" => return inner.copy().map_or(Pressed::Taken, Pressed::Copy),
                    "x" => return inner.cut().map_or(Pressed::Taken, Pressed::Copy),
                    "v" if writable => return Pressed::Paste,
                    _ => {}
                }
            }
            if held.ctrl && held.alt && matches!(key, "Up" | "Down") {
                view.add_caret(desk, key == "Up");
                return Pressed::Taken;
            }
            let command = common(key, held).or_else(|| for_code(key, held).filter(|_| code));
            if let Some(command) = command {
                inner.run(command);
                return Pressed::Taken;
            }
            let main = inner.carets.main();
            let several = inner.carets.all().len() > 1;
            if key == "Escape" && (several || !main.is_empty()) {
                inner.run(Command::OneCaret);
                return Pressed::Taken;
            }
            let typed = text.filter(|text| !text.is_empty() && !text.contains(char::is_control));
            match typed.filter(|_| writable && !held.ctrl && !held.alt) {
                Some(typed) => {
                    inner.type_text(typed);
                    Pressed::Taken
                }
                None => Pressed::Left,
            }
        })
        .unwrap_or(Pressed::Left)
    }
}
