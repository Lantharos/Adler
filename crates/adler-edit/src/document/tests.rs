use super::*;
use crate::{Command, Query};

/// Numbers that look random and are the same every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % sides
    }
}

fn place(text: &str, dice: &mut Dice) -> usize {
    text.floor_char_boundary(dice.roll(text.len() + 1))
}

const PIECES: [&str; 7] = ["a", "ö", "\n", "one\ntwo", "", "👩‍👩‍👧", "  \n\n"];

#[test]
fn edits_and_undoing_them_agree_with_a_plain_string() {
    let mut dice = Dice(7);
    for _ in 0..40 {
        let start = "fn a() {\n    béta();\n}\n".repeat(dice.roll(4));
        let document = Document::new(&start);
        document.find(Query {
            text: "a".into(),
            ..Query::default()
        });
        let mut text = start.clone();
        let mut was = vec![start.clone()];
        for _ in 0..30 {
            let mut places: Vec<usize> = (0..2 * (1 + dice.roll(3)))
                .map(|_| place(&text, &mut dice))
                .collect();
            places.sort();
            places.dedup();
            let edits: Vec<Edit> = places
                .as_chunks()
                .0
                .iter()
                .map(|&[start, end]| Edit::new(start..end, PIECES[dice.roll(PIECES.len())]))
                .collect();
            for edit in edits.iter().rev() {
                text.replace_range(edit.range.clone(), &edit.text);
            }
            document.edit(edits);
            assert_eq!(document.text(), text);
            let matches = text.matches(['a', 'A']).count();
            assert_eq!(document.state().matches, matches);
            assert_eq!(document.state().lines, text.matches('\n').count() + 1);
            if was.last() != Some(&text) {
                was.push(text.clone());
            }
        }
        while document.state().can_undo {
            document.undo();
        }
        assert_eq!(document.text(), start);
        while document.state().can_redo {
            document.redo();
        }
        assert_eq!(document.text(), text);
    }
}

#[test]
fn many_edits_at_once_are_the_same_as_few() {
    let text = "one two\n".repeat(2000);
    let document = Document::new(&text);
    document.find(Query {
        text: "two".into(),
        ..Query::default()
    });
    assert_eq!(document.replace_all("zwei\n"), 2000);
    assert_eq!(document.text(), text.replace("two", "zwei\n"));
    document.undo();
    assert_eq!(document.text(), text);
}

fn typed(document: &Document, text: &str) {
    for character in text.chars() {
        document.act(|inner| inner.type_text(character.encode_utf8(&mut [0; 4])));
    }
}

#[test]
fn words_are_undone_one_at_a_time_at_every_caret() {
    let document = Document::new("\n");
    document.set_carets([Caret::at(0), Caret::at(1)]);
    typed(&document, "one two");
    assert_eq!(document.text(), "one two\none two");
    document.run(Command::EraseBefore);
    document.run(Command::EraseBefore);
    assert_eq!(document.text(), "one t\none t");
    document.undo();
    assert_eq!(document.text(), "one two\none two");
    document.undo();
    assert_eq!(document.text(), "one\none");
    document.undo();
    assert_eq!(document.text(), "\n");
    assert!(!document.is_changed());
    document.redo();
    document.redo();
    document.redo();
    assert_eq!(document.text(), "one t\none t");
}

#[test]
fn what_is_typed_during_a_save_is_unsaved() {
    let document = Document::new("");
    typed(&document, "ab");
    let saved: Result<(), ()> = document.save(|text| {
        assert_eq!(text, "ab");
        assert!(document.is_changed());
        typed(&document, "c");
        Ok(())
    });
    assert!(saved.is_ok() && document.is_changed());
    document.undo();
    assert_eq!(document.text(), "ab");
    assert!(!document.is_changed());
    assert!(document.save(|_| Err(())).is_err());
    assert!(document.is_changed());
}

#[test]
fn saving_is_remembered_through_undoing() {
    let document = Document::new("");
    typed(&document, "ab");
    document.mark_saved();
    typed(&document, "c");
    assert!(document.is_changed());
    document.undo();
    assert_eq!(document.text(), "ab");
    assert!(!document.is_changed());
    document.undo();
    typed(&document, "x");
    assert!(document.is_changed());
}

#[test]
fn line_ends_come_back_the_way_they_were() {
    let windows = Document::new("a\r\nb\r\n");
    windows.select(1, 1);
    windows.run(Command::NewLine);
    assert_eq!(windows.text(), "a\r\n\r\nb\r\n");
    let mixed = Document::new("a\r\nb\n");
    assert_eq!(mixed.text(), "a\r\nb\n");
}

#[test]
fn carets_that_meet_become_one() {
    let document = Document::new("abc");
    document.set_carets([Caret::at(1), Caret::at(2), Caret::at(3)]);
    document.run(Command::EraseBefore);
    assert_eq!(document.text(), "");
    assert_eq!(document.carets(), [Caret::at(0)]);
}

fn code(text: &str) -> Document {
    let document = Document::new(text);
    document.set_manners(Manners {
        indent: Some(Indent::Spaces(2)),
        close_brackets: true,
        comment: Some("//".into()),
        ..Manners::default()
    });
    document
}

#[test]
fn brackets_close_and_indent() {
    let document = code("");
    typed(&document, "f({");
    assert_eq!(document.text(), "f({})");
    document.run(Command::NewLine);
    typed(&document, "x");
    assert_eq!(document.text(), "f({\n  x\n})");
    document.select(9, 9);
    typed(&document, ")");
    assert_eq!(document.text(), "f({\n  x\n})");
    let document = code("if {\n  a\n  ");
    document.select(11, 11);
    typed(&document, "}");
    assert_eq!(document.text(), "if {\n  a\n}");
}

#[test]
fn lines_move_copy_and_go() {
    let document = code("a\nb\nc");
    document.select(4, 4);
    document.run(Command::MoveLinesUp);
    assert_eq!(document.text(), "a\nc\nb");
    assert_eq!(document.main_caret(), Caret::at(2));
    document.run(Command::MoveLinesDown);
    assert_eq!(document.text(), "a\nb\nc");
    document.run(Command::CopyLinesUp);
    assert_eq!(
        (document.text().as_str(), document.main_caret().head),
        ("a\nb\nc\nc", 4)
    );
    document.run(Command::CopyLinesDown);
    assert_eq!(
        (document.text().as_str(), document.main_caret().head),
        ("a\nb\nc\nc\nc", 6)
    );
    document.run(Command::SelectAll);
    document.run(Command::DeleteLines);
    assert_eq!(document.text(), "");
}

#[test]
fn comments_toggle_at_the_least_indent() {
    let document = code("  a\n\n    b");
    document.run(Command::SelectAll);
    document.run(Command::ToggleComment);
    assert_eq!(document.text(), "  // a\n\n  //   b");
    document.run(Command::ToggleComment);
    assert_eq!(document.text(), "  a\n\n    b");
}

#[test]
fn folds_hide_lines_and_open_for_the_caret() {
    let document = code("a {\n  b {\n    c\n  }\n}\nd");
    document.act(|inner| {
        inner.toggle_fold(1);
        inner.toggle_fold(0);
        assert_eq!(inner.folds.hidden(), 4);
        assert_eq!(inner.folds.above(3), (0, 0));
        assert_eq!(inner.folds.above(5), (4, 5));
        assert_eq!(inner.folds.line_shown(1), 5);
    });
    document.select(0, 0);
    typed(&document, "x\n");
    document.act(|inner| assert_eq!(inner.folds.above(6), (4, 6)));
    document.select(8, 8);
    document.act(|inner| {
        assert_eq!(inner.folds.hidden(), 2);
        assert_eq!(inner.folds.above(4), (0, 2));
    });
}

#[test]
fn a_new_text_changes_only_what_is_different() {
    let document = Document::new("aaa ö bbb");
    document.select(9, 9);
    document.set_text("aaa ü bbb");
    assert_eq!(document.text(), "aaa ü bbb");
    assert_eq!(document.main_caret(), Caret::at(9));
    document.set_text("aaa bbb");
    document.set_text("aaaa bbb");
    assert_eq!(document.text(), "aaaa bbb");
    document.undo();
    assert_eq!(document.text(), "aaa bbb");
}

#[test]
fn what_is_selected_moves_to_where_it_is_dropped() {
    let document = Document::new("one two three");
    document.select(0, 4);
    document.act(|inner| inner.drop_selected(8, false));
    assert_eq!(document.text(), "two one three");
    assert_eq!(document.selected_text(), "one ");
    document.act(|inner| inner.drop_selected(0, true));
    assert_eq!(document.text(), "one two one three");
}

#[test]
fn matches_are_replaced_with_their_groups() {
    let text = "let one = 1;\nlet two = 2;\nlets";
    let document = Document::new(text);
    document.find(Query {
        text: r"let (\w+)".into(),
        pattern: true,
        ..Query::default()
    });
    document.find_here();
    document.replace("const $1$1");
    assert_eq!(document.text(), "const oneone = 1;\nlet two = 2;\nlets");
    assert_eq!(document.selected_text(), "let two");
    assert_eq!(document.replace_all("$1"), 1);
    assert_eq!(document.text(), "const oneone = 1;\ntwo = 2;\nlets");
    document.undo();
    document.undo();
    assert_eq!(document.text(), text);
}
