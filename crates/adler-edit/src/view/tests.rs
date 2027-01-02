use std::time::Instant;

use adler_scene::{Button, Color, Drawing, Fonts, GlyphAtlas, Room, TextStyle};

use super::*;
use crate::document::{Caret, Edit, Indent, Manners};

/// A view of a document with its room, which lays out without a window.
struct Desktop {
    view: View,
    fonts: Fonts,
    room: Room,
    atlas: GlyphAtlas,
}

impl Desktop {
    fn new(text: &str, wrap: bool, size: [f32; 2]) -> Self {
        let mut view = View::default();
        view.set_document(Some(Document::new(text)));
        view.set_look(Look {
            wrap,
            line_numbers: true,
            folding: true,
            marks: true,
            ..Look::default()
        });
        view.set_focused(true);
        let mut desktop = Self {
            view,
            fonts: Fonts::find(),
            room: Room {
                size,
                padding: [10.0, 24.0, 10.0, 6.0],
                scale: 1.0,
                style: TextStyle::default(),
                color: Color::hex(0xff_ff_ff),
            },
            atlas: GlyphAtlas::new(1024),
        };
        desktop.show();
        desktop
    }

    fn document(&self) -> Document {
        self.view.document().expect("it shows one").clone()
    }

    fn show(&mut self) -> Vec<[f32; 4]> {
        self.view.show(self.room, &mut self.fonts.borrow_mut());
        self.view.prepare(&mut self.atlas);
        let changes = self.view.scenery.changes.clone();
        self.view.settle();
        changes
    }

    fn press(&mut self, key: &str, text: Option<&str>, held: Modifiers) -> Pressed {
        let pressed = self
            .view
            .press(&mut self.fonts.borrow_mut(), Press { key, text, held });
        self.show();
        pressed
    }

    fn key(&mut self, key: &str) {
        self.press(key, None, Modifiers::default());
    }

    /// Clicks once, long after any click before.
    fn click(&mut self, at: [f32; 2], held: Modifiers) {
        let hand = Hand { at, held };
        let system = &mut *self.fonts.borrow_mut();
        self.view.pointing = Pointing::default();
        self.view.press_button(system, Button::Left, hand);
        self.view.release_button(system, false);
    }

    /// The middle of the character before a place on screen.
    fn caret(&self) -> [f32; 2] {
        let [x, y, _, height] = self.view.caret().expect("the caret is on screen");
        [x, y + height * 0.5]
    }

    fn head(&self) -> usize {
        self.document().main_caret().head
    }
}

const CODE: &str = "fn main() {\n    let größe = 1;\n\n    print(größe);\n}\n";

#[test]
fn a_click_puts_the_caret_where_it_is_drawn() {
    for wrap in [false, true] {
        let text = "Ein Satz, der über mehrere Zeilen geht, wenn es eng wird. שלום עולם 👩‍👩‍👧 und\tTab\n\nEnde";
        let mut desktop = Desktop::new(text, wrap, [260.0, 400.0]);
        let document = desktop.document();
        let mut at = 0;
        while at < text.len() {
            document.select(at, at);
            desktop.show();
            let place = desktop.caret();
            document.select(0, 0);
            desktop.click(place, Modifiers::default());
            desktop.show();
            assert_eq!(desktop.caret(), place, "at {at}, wrapped: {wrap}");
            at = document.snapshot().after(at);
        }
    }
}

#[test]
fn a_caret_keeps_its_column_over_short_lines() {
    let mut desktop = Desktop::new(CODE, false, [600.0, 400.0]);
    desktop.document().select(16, 16);
    desktop.key("End");
    let end = desktop.caret()[0];
    desktop.key("Down");
    desktop.key("Down");
    assert!((desktop.caret()[0] - end).abs() < 8.0);
    desktop.key("Home");
    assert_eq!(desktop.head(), CODE.find("print").expect("it is there"));
    desktop.key("Home");
    assert_eq!(desktop.head(), CODE.find("    print").expect("it is there"));
}

#[test]
fn going_right_through_the_whole_text_ends_at_its_end() {
    let text = "a\tb 👩‍👩‍👧 ü\nund שלום עולם abc\nzuletzt";
    let mut desktop = Desktop::new(text, true, [300.0, 300.0]);
    let mut steps = 0;
    while desktop.head() < text.len() {
        desktop.key("Right");
        steps += 1;
        assert!(steps < 100, "stuck at {}", desktop.head());
    }
}

#[test]
fn only_what_changed_is_drawn_again() {
    let text = "Zeile\n".repeat(10_000);
    let mut desktop = Desktop::new(&text, false, [600.0, 400.0]);
    desktop.document().select(6, 6);
    desktop.show();
    assert!(desktop.show().is_empty());

    desktop.view.press(
        &mut desktop.fonts.borrow_mut(),
        Press {
            key: "a",
            text: Some("a"),
            held: Modifiers::default(),
        },
    );
    let row = desktop.view.metrics.row;
    let changes = desktop.show();
    let highest = changes
        .iter()
        .map(|area| area[1] + area[3])
        .fold(0.0, f32::max);
    assert!(highest <= 10.0 + row * 2.5, "{changes:?}");

    let caret = desktop.view.scenery.lit.clone();
    desktop.view.blink(Instant::now() + BLINK);
    assert!(desktop.view.changed());
    assert_eq!(desktop.show(), caret);
}

#[test]
fn lines_that_stay_keep_their_layout() {
    let text = "eine Zeile\n".repeat(100);
    let mut desktop = Desktop::new(&text, true, [300.0, 400.0]);
    let laid_out = desktop.view.stamps;
    desktop.document().edit([Edit::new(3..3, "x\ny")]);
    desktop.show();
    assert!(desktop.view.stamps - laid_out <= 2);
    desktop.document().edit([Edit::new(3..6, "")]);
    desktop.show();
    assert!(desktop.view.stamps - laid_out <= 4);
}

#[test]
fn scrolling_down_and_up_again_arrives_where_it_started() {
    let text: String = (0..2000)
        .map(|line| format!("{} {}\n", line, "wort ".repeat(line % 60)))
        .collect();
    let mut desktop = Desktop::new(&text, true, [300.0, 400.0]);
    let scroll = |desktop: &mut Desktop, by: f32| {
        desktop
            .view
            .scroll_by(&mut desktop.fonts.borrow_mut(), [0.0, by]);
        desktop.show();
    };
    for _ in 0..200 {
        scroll(&mut desktop, 133.0);
    }
    for _ in 0..200 {
        scroll(&mut desktop, -133.0);
    }
    assert_eq!(desktop.view.scrolled().expect("it is shown").top, 0.0);
    scroll(&mut desktop, f32::MAX);
    let Scrolled {
        top, height, room, ..
    } = desktop.view.scrolled().expect("it is shown");
    assert!((top + room[1] - height).abs() < 1.0);
    let last = desktop.view.scenery.blocks.last().expect("lines show");
    assert_eq!(last.line, 2000);
}

#[test]
fn the_caret_stays_on_screen() {
    let text = "Zeile\n".repeat(5000);
    let mut desktop = Desktop::new(&text, false, [400.0, 300.0]);
    for _ in 0..40 {
        desktop.key("Next");
        desktop.caret();
    }
    desktop.press(
        "End",
        None,
        Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
    );
    assert_eq!(desktop.head(), text.len());
    desktop.caret();
}

#[test]
fn folded_lines_are_gone_until_their_dots_are_clicked() {
    let mut desktop = Desktop::new(CODE, false, [600.0, 400.0]);
    let arrow = [desktop.view.metrics.gutter - 5.0, 15.0];
    desktop.click(arrow, Modifiers::default());
    desktop.show();
    assert_eq!(desktop.view.scenery.blocks.len(), 2);
    desktop.document().select(11, 11);
    desktop.show();
    let [x, y] = desktop.caret();
    desktop.key("Right");
    assert_eq!(desktop.head(), CODE.rfind('}').expect("it is there"));
    desktop.click([x + 8.0, y], Modifiers::default());
    desktop.show();
    assert_eq!(desktop.view.scenery.blocks.len(), 6);
}

#[test]
fn dragging_with_alt_selects_a_rectangle() {
    let text = "abcdef\nab\nabcdef\n";
    let mut desktop = Desktop::new(text, false, [600.0, 400.0]);
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    desktop.room.style.family = adler_scene::FontFamily::Mono;
    desktop.show();
    desktop.document().select(1, 1);
    desktop.show();
    let from = desktop.caret();
    desktop.document().select(14, 14);
    desktop.show();
    let to = desktop.caret();
    let system = desktop.fonts.clone();
    let system = &mut *system.borrow_mut();
    let hand = |at| Hand { at, held: alt };
    desktop.view.press_button(system, Button::Left, hand(from));
    desktop.view.drag(system, hand(to));
    desktop.view.release_button(system, false);
    assert_eq!(
        desktop.document().carets(),
        [Caret::new(1, 4), Caret::new(8, 9), Caret::new(11, 14)]
    );
}

#[test]
fn a_line_without_an_end_is_laid_out_only_where_it_shows() {
    let text = "wort ".repeat(200_000);
    for wrap in [false, true] {
        let mut desktop = Desktop::new(&text, wrap, [600.0, 400.0]);
        desktop.key("End");
        desktop.press("x", Some("x"), Modifiers::default());
        assert!(desktop.view.stamps < 20, "{}", desktop.view.stamps);
        if !wrap {
            assert_eq!(desktop.head(), text.len() + 1);
        }
    }
}

#[test]
fn what_an_input_method_composes_shows_at_the_caret() {
    let mut desktop = Desktop::new("ab", false, [600.0, 400.0]);
    let document = desktop.document();
    document.select(1, 1);
    desktop.show();
    let before = desktop.caret()[0];
    document.compose([0, 0], "", "かな", Some(2..2));
    desktop.show();
    assert!(desktop.caret()[0] > before + 10.0);
    assert_eq!(document.text(), "ab");
    document.compose([1, 0], "仮名", "", None);
    desktop.show();
    assert_eq!(document.text(), "仮名b");
}

#[test]
fn a_screen_reader_finds_the_text_and_the_selection() {
    let mut desktop = Desktop::new(CODE, false, [600.0, 400.0]);
    desktop.document().set_manners(Manners {
        indent: Some(Indent::Spaces(4)),
        ..Manners::default()
    });
    desktop.document().select(3, 7);
    desktop.show();
    let read = desktop.view.read();
    let text: String = read.runs.iter().map(|run| run.text.as_str()).collect();
    assert_eq!(text, CODE);
    let [from, to] = read.selection.expect("something is selected");
    assert_eq!((from.run, from.character, to.character), (0, 3, 7));
    desktop.view.select_read([to, from]);
    assert_eq!(desktop.document().main_caret(), Caret::new(7, 3));
}
