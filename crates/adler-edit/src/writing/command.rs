use crate::document::{Caret, Carets, Inner};

/// What a key or a menu can do to a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Undo,
    Redo,
    SelectAll,
    /// Goes back to one caret, then to nothing selected.
    OneCaret,
    /// Selects the lines with carets in them.
    SelectLine,
    /// Selects the next place with the same text too.
    AddNextSame,
    /// Selects every place with the same text.
    SelectSame,
    NewLine,
    /// Indents, or puts in what one indent is.
    Tab,
    Indent,
    Outdent,
    EraseBefore,
    EraseAfter,
    EraseWordBefore,
    EraseWordAfter,
    EraseLineBefore,
    EraseLineAfter,
    ToggleComment,
    MoveLinesUp,
    MoveLinesDown,
    CopyLinesUp,
    CopyLinesDown,
    DeleteLines,
    LineBelow,
    LineAbove,
    TrimLineEnds,
    /// Goes to the bracket that belongs to the one at the caret.
    OtherBracket,
    Fold,
    Unfold,
    FoldAll,
    UnfoldAll,
}

impl Command {
    /// Every command, with its name in an interface.
    pub const ALL: [(&str, Self); 31] = [
        ("undo", Self::Undo),
        ("redo", Self::Redo),
        ("selectAll", Self::SelectAll),
        ("oneCaret", Self::OneCaret),
        ("selectLine", Self::SelectLine),
        ("addNextSame", Self::AddNextSame),
        ("selectSame", Self::SelectSame),
        ("newLine", Self::NewLine),
        ("tab", Self::Tab),
        ("indent", Self::Indent),
        ("outdent", Self::Outdent),
        ("eraseBefore", Self::EraseBefore),
        ("eraseAfter", Self::EraseAfter),
        ("eraseWordBefore", Self::EraseWordBefore),
        ("eraseWordAfter", Self::EraseWordAfter),
        ("eraseLineBefore", Self::EraseLineBefore),
        ("eraseLineAfter", Self::EraseLineAfter),
        ("toggleComment", Self::ToggleComment),
        ("moveLinesUp", Self::MoveLinesUp),
        ("moveLinesDown", Self::MoveLinesDown),
        ("copyLinesUp", Self::CopyLinesUp),
        ("copyLinesDown", Self::CopyLinesDown),
        ("deleteLines", Self::DeleteLines),
        ("lineBelow", Self::LineBelow),
        ("lineAbove", Self::LineAbove),
        ("trimLineEnds", Self::TrimLineEnds),
        ("otherBracket", Self::OtherBracket),
        ("fold", Self::Fold),
        ("unfold", Self::Unfold),
        ("foldAll", Self::FoldAll),
        ("unfoldAll", Self::UnfoldAll),
    ];

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, command)| *command)
    }

    /// Whether it changes the text.
    fn writes(self) -> bool {
        !matches!(
            self,
            Self::SelectAll
                | Self::OneCaret
                | Self::SelectLine
                | Self::AddNextSame
                | Self::SelectSame
                | Self::OtherBracket
                | Self::Fold
                | Self::Unfold
                | Self::FoldAll
                | Self::UnfoldAll
        )
    }
}

impl Inner {
    pub(crate) fn run(&mut self, command: Command) {
        if command.writes() && self.manners.read_only {
            return;
        }
        match command {
            Command::Undo => self.undo(),
            Command::Redo => self.redo(),
            Command::SelectAll => self.place(Carets::one(Caret::new(0, self.text.len()))),
            Command::OneCaret => self.one_caret(),
            Command::SelectLine => self.select_lines(),
            Command::AddNextSame => self.add_next_same(),
            Command::SelectSame => self.select_same(),
            Command::NewLine => self.new_line(),
            Command::Tab => self.tab(),
            Command::Indent => self.indent(),
            Command::Outdent => self.outdent(),
            Command::EraseBefore => self.erase_before(),
            Command::EraseAfter => self.erase(|text, at| at..text.after(at)),
            Command::EraseWordBefore => self.erase(|text, at| text.word_before(at)..at),
            Command::EraseWordAfter => self.erase(|text, at| at..text.word_after(at)),
            Command::EraseLineBefore => self.erase(|text, at| {
                let start = text.line_start(text.line_at(at));
                if start == at {
                    text.before(at)..at
                } else {
                    start..at
                }
            }),
            Command::EraseLineAfter => self.erase(|text, at| {
                let end = text.line_end(text.line_at(at));
                at..if end == at { text.after(at) } else { end }
            }),
            Command::ToggleComment => self.toggle_comment(),
            Command::MoveLinesUp => self.move_lines(false),
            Command::MoveLinesDown => self.move_lines(true),
            Command::CopyLinesUp => self.copy_lines(false),
            Command::CopyLinesDown => self.copy_lines(true),
            Command::DeleteLines => self.delete_lines(),
            Command::LineBelow => self.blank_line(true),
            Command::LineAbove => self.blank_line(false),
            Command::TrimLineEnds => self.trim_line_ends(),
            Command::OtherBracket => self.other_bracket(),
            Command::Fold => self.fold_here(),
            Command::Unfold => self.unfold_here(),
            Command::FoldAll => self.fold_all(),
            Command::UnfoldAll => self.unfold_all(),
        }
    }

    fn one_caret(&mut self) {
        let main = self.carets.main();
        self.place(if self.carets.all().len() > 1 {
            self.carets.only_main()
        } else {
            Carets::one(Caret::at(main.head))
        });
    }

    fn select_lines(&mut self) {
        let text = &self.text;
        let carets = self.carets.map(|caret| {
            let start = text.line_start(text.line_at(caret.start()));
            let last = text.line_at(caret.end());
            Caret::new(start, text.line_past(last))
        });
        self.place(carets);
    }
}
