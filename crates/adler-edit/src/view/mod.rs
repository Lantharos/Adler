//! The view of a document. It lays out only the lines on screen, and keeps them until they change.

mod input;
mod layout;
mod look;
mod paint;
mod read;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::ops::Range;
use std::time::{Duration, Instant};

use adler_scene::{Rasterized, Room, TextSystem};

use crate::document::{Document, Inner};
pub use input::keys::{Modifiers, Press, Pressed};
use input::pointer::Pointing;
pub use input::pointer::{Hand, Shape};
use layout::line::Shown;
use layout::lines::{Desk, Lines};
use layout::scroll::Anchor;
pub use layout::scroll::Scrolled;
pub use look::{EditorColors, Look, RunLook};
use paint::scenery::Scenery;
pub use read::{field_units, read_field};

/// How long the caret shows before it is gone for as long.
const BLINK: Duration = Duration::from_millis(530);

/// Measures in pixels of the screen, unless they say otherwise.
#[derive(Clone, Copy, Default)]
struct Metrics {
    scale: f32,
    width: f32,
    height: f32,
    /// The height of a row, which is a whole number.
    row: f32,
    /// From the top of a row.
    baseline: f32,
    ascent: f32,
    descent: f32,
    /// The width of a digit, in pixels of the interface.
    digit: f32,
    padding: [f32; 4],
    /// The width of what is left of the text: line numbers and arrows to fold.
    gutter: f32,
}

impl Metrics {
    /// Where the text starts from the left when it isn't scrolled.
    fn left(&self) -> f32 {
        self.gutter + self.padding[3]
    }

    /// How wide the text can be, in pixels of the interface.
    fn text_width(&self) -> f32 {
        ((self.width - self.left() - self.padding[1]) / self.scale).max(self.digit * 4.0)
    }
}

/// How much of the document the view has caught up with.
#[derive(Clone, Copy, Default, PartialEq)]
struct Seen {
    revision: u64,
    touched: u64,
    folds: u64,
    follow: u64,
    jump: u64,
    tab: usize,
}

/// A document on screen: what of it shows, where the pointer does what, and what keys do.
pub struct View {
    document: Option<Document>,
    look: Look,
    room: Option<Room>,
    metrics: Metrics,
    lines: Lines,
    anchor: Anchor,
    /// How far it is scrolled to the side, and the widest line seen so far.
    left: f32,
    widest: f32,
    seen: Seen,
    /// What else than the document changed since the last frame.
    dirty: bool,
    /// Whether the next frame brings the main caret into sight.
    follow: bool,
    /// How many more rows than lines there are for each byte, when lines wrap.
    spread: f32,
    spread_of: (usize, usize),
    stamps: u64,
    scenery: Scenery,
    /// The numbers of the lines on screen.
    numbers: HashMap<usize, Shown>,
    /// The arrows next to folded lines and to those that can be.
    arrows: [Option<Rasterized>; 2],
    /// What an empty document shows, while it is empty.
    placeholder: Option<Shown>,
    focused: bool,
    blinking: bool,
    /// Whether the caret is in the half of its blinking in which it shows, and until when.
    lit: bool,
    blinks: Option<Instant>,
    /// Whether that changed since the last frame.
    relit: bool,
    pointing: Pointing,
    scrolled: Option<Scrolled>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            document: None,
            look: Look::default(),
            room: None,
            metrics: Metrics::default(),
            lines: Lines::default(),
            anchor: Anchor::default(),
            left: 0.0,
            widest: 0.0,
            seen: Seen::default(),
            dirty: true,
            follow: false,
            spread: 0.0,
            spread_of: (0, 0),
            stamps: 0,
            scenery: Scenery::default(),
            numbers: HashMap::new(),
            arrows: [None, None],
            placeholder: None,
            focused: false,
            blinking: true,
            lit: true,
            blinks: None,
            relit: false,
            pointing: Pointing::default(),
            scrolled: None,
        }
    }
}

impl View {
    pub fn document(&self) -> Option<&Document> {
        self.document.as_ref()
    }

    /// Shows a document, from where it was scrolled to before.
    pub fn set_document(&mut self, document: Option<Document>) {
        let number = |document: &Option<Document>| document.as_ref().map(Document::number);
        if number(&self.document) == number(&document) {
            return;
        }
        self.document = document;
        self.seen = Seen::default();
        self.start_over();
        self.left = 0.0;
        self.pointing = Pointing::default();
        self.follow = false;
    }

    pub fn set_look(&mut self, look: Look) {
        if self.look == look {
            return;
        }
        let same_rows = self.look.wrap == look.wrap
            && self.look.line_numbers == look.line_numbers
            && self.look.folding == look.folding
            && self.look.runs == look.runs;
        self.look = look;
        self.dirty = true;
        self.scenery.whole = true;
        self.placeholder = None;
        if !same_rows {
            self.room = None;
            if self.look.wrap {
                self.left = 0.0;
            }
        }
    }

    fn start_over(&mut self) {
        self.lines.clear();
        self.numbers.clear();
        self.placeholder = None;
        self.widest = 0.0;
        self.spread_of = (0, 0);
        self.dirty = true;
        self.scenery.whole = true;
    }

    /// Says whether what someone types goes here.
    pub fn set_focused(&mut self, focused: bool) {
        if self.focused != focused {
            self.focused = focused;
            self.dirty = true;
            self.stop_blinking();
        }
    }

    /// Lets the caret blink, or stay.
    pub fn set_blinking(&mut self, blinking: bool) {
        if self.blinking != blinking {
            self.blinking = blinking;
            self.stop_blinking();
        }
    }

    /// Shows the caret for a whole while again.
    fn stop_blinking(&mut self) {
        self.relit |= !self.lit;
        self.lit = true;
        self.blinks = (self.focused && self.blinking).then(|| Instant::now() + BLINK);
    }

    /// When to call [`blink`](Self::blink) next.
    pub fn blinks_at(&self) -> Option<Instant> {
        self.blinks
    }

    /// Shows or hides the caret if it is time to. Says whether it did.
    pub fn blink(&mut self, now: Instant) -> bool {
        let due = self.blinks.is_some_and(|at| at <= now);
        if due {
            self.lit = !self.lit;
            self.relit = true;
            self.blinks = Some(now + BLINK);
        }
        due
    }

    /// Whether it would look different in a new frame.
    pub fn changed(&self) -> bool {
        self.dirty
            || self.relit
            || self
                .document
                .as_ref()
                .is_some_and(|document| document.touched() != self.seen.touched)
    }

    /// Looks at the document while nobody else can change it.
    fn with<T>(
        &mut self,
        system: &mut TextSystem,
        look: impl FnOnce(&mut Self, &mut Desk) -> T,
    ) -> Option<T> {
        let document = self.document.clone()?;
        self.room?;
        Some(document.quietly(|inner| {
            let mut desk = Desk { inner, system };
            self.catch_up(desk.inner);
            let result = look(self, &mut desk);
            self.catch_up(desk.inner);
            result
        }))
    }

    /// Follows what happened to the document since the last look.
    fn catch_up(&mut self, inner: &mut Inner) {
        let tab = self.tab(inner);
        let fresh = self.seen == Seen::default();
        if fresh || self.seen.folds != inner.folds.version || self.seen.tab != tab {
            self.lines.clear();
        }
        if self.seen.revision != inner.revision {
            let guess = self.guess();
            match inner.since(self.seen.revision).filter(|_| !fresh) {
                Some(splices) => {
                    let splices: Vec<_> = splices.copied().collect();
                    for splice in &splices {
                        self.anchor.follow(splice);
                        self.lines
                            .follow(splice, splices.len() == 1, guess, &inner.text);
                    }
                }
                None => self.start_over(),
            }
        }
        if self.seen.jump != inner.jump {
            self.anchor = Anchor::line(inner.first);
            self.follow = false;
        } else if self.seen.follow != inner.follow {
            self.follow = true;
            self.stop_blinking();
        }
        self.dirty |= self.seen.touched != inner.touched;
        self.anchor.line = inner
            .folds
            .above(self.anchor.line.min(inner.text.lines() - 1))
            .1;
        self.seen = Seen {
            revision: inner.revision,
            touched: inner.touched,
            folds: inner.folds.version,
            follow: inner.follow,
            jump: inner.jump,
            tab,
        };
    }

    /// Takes the measures of the room there is. What was laid out for other ones is of no use.
    fn measure(&mut self, room: Room, system: &mut TextSystem, lines: usize) {
        let font = system.flow_metrics(room.style);
        let scale = room.scale;
        let natural = font.ascent + font.descent;
        let height = room.style.line_height.map_or(natural * 1.2, |height| {
            natural.max(room.style.size) * height
        });
        let row = (height * scale).round().max(1.0);
        let (ascent, descent) = (font.ascent * scale, font.descent * scale);
        let before = self.metrics;
        self.metrics = Metrics {
            scale,
            width: (room.size[0] * scale).round(),
            height: (room.size[1] * scale).round(),
            row,
            baseline: ((row - ascent - descent) * 0.5 + ascent).round(),
            ascent,
            descent,
            digit: font.digit,
            padding: room.padding.map(|side| (side * scale).round()),
            gutter: self.gutter_width(lines, font.digit, scale),
        };
        let now = self.metrics;
        let same = self.room.is_some_and(|room_before| {
            room_before.style == room.style
                && before.scale == now.scale
                && (!self.look.wrap || before.text_width() == now.text_width())
        });
        if !same {
            self.start_over();
        }
        if self.room != Some(room) || before.gutter != now.gutter {
            self.dirty = true;
            self.scenery.whole = true;
        }
        self.room = Some(room);
    }

    fn run_look(&self, inner: &Inner, style: u16) -> RunLook {
        let name = inner.runs.names().get(usize::from(style));
        name.and_then(|name| self.look.runs.get(*name))
            .copied()
            .unwrap_or_default()
    }

    /// The runs in a range that change how wide the text is.
    fn bends(&self, inner: &Inner, place: Range<usize>) -> Vec<(Range<usize>, u16)> {
        inner
            .runs
            .within(place.clone())
            .filter(|(_, style)| {
                let look = self.run_look(inner, *style);
                look.weight.is_some() || look.italic
            })
            .map(|(range, style)| {
                let range = range.start.max(place.start)..range.end.min(place.end);
                (range.start - place.start..range.end - place.start, *style)
            })
            .collect()
    }
}
