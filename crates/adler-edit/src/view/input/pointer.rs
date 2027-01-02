use std::ops::Range;
use std::time::{Duration, Instant};

use adler_scene::{Button, TextSystem};

use super::keys::{Modifiers, Pressed};
use crate::document::{Caret, Carets};
use crate::view::View;
use crate::view::layout::line::SwapKind;
use crate::view::layout::lines::Desk;

/// How long the second click of a double click may take to follow, and how far off it may be.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const SAME_PLACE: f32 = 4.0;
/// How close to the top or bottom a drag starts to scroll, and how fast it does for every pixel
/// further out, in pixels of the interface for each second.
const EDGE: f32 = 8.0;
const SPEED: f32 = 14.0;

/// Where the mouse is, and what is held down with it.
#[derive(Clone, Copy, Debug)]
pub struct Hand {
    /// From the top left of the view, in pixels of the interface.
    pub at: [f32; 2],
    pub held: Modifiers,
}

/// How the mouse looks over a part of the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Arrow,
    Text,
    /// Over something to click.
    Finger,
    /// While a rectangle is selected.
    Cross,
}

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Character,
    Word,
    Line,
}

enum Drag {
    /// Selects from what was pressed first, next to what others have selected.
    Select {
        unit: Unit,
        from: Range<usize>,
        others: Vec<Caret>,
    },
    /// Selects a rectangle from a line and a column.
    Columns {
        from: (usize, usize),
        others: Vec<Caret>,
    },
    /// Takes what is selected to another place, once it has moved away from where it was pressed.
    Carry { from: [f32; 2] },
}

#[derive(Default)]
pub(crate) struct Pointing {
    over: Option<[f32; 2]>,
    at_gutter: bool,
    drag: Option<Drag>,
    /// Whether what was selected here is on its way to another place.
    pub(super) carried: bool,
    /// Where text that is held over the view would go.
    pub(super) drop: Option<Caret>,
    clicks: Option<(Instant, [f32; 2], u32)>,
    pub(super) hand: Option<Hand>,
    /// When a drag past an edge scrolled last.
    pub(super) scrolled: Option<Instant>,
}

impl Pointing {
    pub(crate) fn over_gutter(&self) -> bool {
        self.at_gutter
    }

    pub(crate) fn scrolls_along(&self) -> bool {
        self.scrolled.is_some()
    }

    /// Where carried text would go.
    pub(crate) fn drop_place(&self) -> Option<Caret> {
        self.drop
    }
}

impl View {
    /// Follows the mouse while no button is down, or learns that it left.
    pub fn hover(&mut self, at: Option<[f32; 2]>) {
        self.pointing.over = at;
        let gutter = self.metrics.gutter / self.metrics.scale.max(1.0);
        let at_gutter = at.is_some_and(|[x, _]| x < gutter);
        self.dirty |= self.look.folding && self.pointing.at_gutter != at_gutter;
        self.pointing.at_gutter = at_gutter;
    }

    pub fn cursor(&self) -> Shape {
        let Some(at) = self.pointing.over else {
            return Shape::Text;
        };
        let [x, y] = at.map(|side| side * self.metrics.scale);
        let block = self.scenery.blocks.iter().find(|block| {
            let height = block.rows as f32 * self.metrics.row;
            (block.top..block.top + height).contains(&y)
        });
        match (&self.pointing.drag, block) {
            (Some(Drag::Columns { .. }), _) => Shape::Cross,
            (None, Some(block)) if x < self.metrics.gutter => {
                if x >= self.arrows_left() && block.fold.is_some() {
                    Shape::Finger
                } else {
                    Shape::Arrow
                }
            }
            _ => Shape::Text,
        }
    }

    /// The row at a height, or the closest one on screen.
    fn row_under(&mut self, desk: &mut Desk, y: f32) -> (usize, usize, usize) {
        self.settle_anchor(desk);
        let y = (y * self.metrics.scale).clamp(0.0, self.metrics.height - 1.0);
        let (mut line, mut part) = (self.anchor.line, self.anchor.part);
        let mut top = -self.anchor.offset;
        loop {
            let height = self.height(desk, line, part);
            if y < top + height {
                break;
            }
            let Some(next) = self.below(desk.inner, line, part) else {
                break;
            };
            top += height;
            (line, part) = next;
        }
        let rows = if self.look.wrap {
            self.lines.get(line).parts[part].rows
        } else {
            1
        };
        let row = ((y - top).max(0.0) / self.metrics.row) as usize;
        (line, part, row.min(rows - 1))
    }

    fn text_x(&self, x: f32) -> f32 {
        x + (self.left - self.metrics.left()) / self.metrics.scale
    }

    pub(super) fn place_under(&mut self, desk: &mut Desk, [x, y]: [f32; 2]) -> Caret {
        let row = self.row_under(desk, y);
        let x = self.text_x(x);
        self.place_in_row(desk, row, x)
    }

    fn column_under(&mut self, desk: &mut Desk, [x, y]: [f32; 2]) -> (usize, usize) {
        let (line, ..) = self.row_under(desk, y);
        let column = (self.text_x(x) / self.metrics.digit).round().max(0.0);
        (line, column as usize)
    }

    /// The start of the folded lines whose dots are at a place.
    fn fold_under(&mut self, desk: &mut Desk, [x, y]: [f32; 2]) -> Option<usize> {
        let (line, part, row) = self.row_under(desk, y);
        let caret = self.place_under(desk, [x, y]);
        let start = desk.inner.text.line_start(line);
        let here = self.lines.get(line);
        let part = if self.look.wrap {
            part
        } else {
            here.part_at(caret.head - start, caret.ends_row)
        };
        let before = if self.look.wrap { 0.0 } else { here.left(part) };
        let from = start + here.parts[part].range.start;
        self.shape(desk, line, part);
        let shown = self.shown(line, part);
        let character = shown.flow.character_at(row, self.text_x(x) - before)?;
        let swaps = &shown.swaps.0;
        swaps
            .iter()
            .find(|swap| swap.kind == SwapKind::Fold && swap.shown.contains(&character.start))
            .map(|swap| from + swap.own.start)
    }

    fn unit_around(desk: &Desk, at: usize, unit: Unit) -> Range<usize> {
        let text = &desk.inner.text;
        match unit {
            Unit::Character => at..at,
            Unit::Word => desk.inner.word_around(at),
            Unit::Line => {
                let line = text.line_at(at);
                text.line_start(line)..text.line_past(line)
            }
        }
    }

    /// Counts the clicks in the same place.
    fn clicks(&mut self, [x, y]: [f32; 2], now: Instant) -> u32 {
        let before = self.pointing.clicks.filter(|&(then, [px, py], _)| {
            now - then <= DOUBLE_CLICK && (x - px).hypot(y - py) <= SAME_PLACE
        });
        let count = before.map_or(1, |(.., count)| count % 3 + 1);
        self.pointing.clicks = Some((now, [x, y], count));
        count
    }

    /// Does what a mouse button is for.
    pub fn press_button(&mut self, system: &mut TextSystem, button: Button, hand: Hand) -> Pressed {
        let clicks = match button {
            Button::Left => self.clicks(hand.at, Instant::now()),
            _ => 1,
        };
        self.pointing.carried = false;
        self.with(system, |view, desk| {
            desk.inner.composing = None;
            if hand.at[0] * view.metrics.scale < view.metrics.gutter {
                if button == Button::Left {
                    view.press_gutter(desk, hand);
                }
                return Pressed::Taken;
            }
            let caret = view.place_under(desk, hand.at);
            let inside = desk
                .inner
                .carets
                .all()
                .iter()
                .any(|selected| selected.start() < caret.head && caret.head < selected.end());
            match button {
                Button::Left => view.press_text(desk, hand, caret, inside, clicks),
                Button::Middle => {
                    desk.inner.place(Carets::one(caret));
                    return Pressed::PasteSelected;
                }
                Button::Right => {
                    if !inside {
                        desk.inner.place(Carets::one(caret));
                    }
                    return Pressed::Menu;
                }
            }
            Pressed::Taken
        })
        .unwrap_or(Pressed::Left)
    }

    fn press_gutter(&mut self, desk: &mut Desk, hand: Hand) {
        let (line, ..) = self.row_under(desk, hand.at[1]);
        let folds = hand.at[0] * self.metrics.scale >= self.arrows_left();
        let foldable =
            self.look.folding && (desk.inner.can_fold(line) || self.lines.get(line).count > 1);
        if folds && foldable {
            desk.inner.toggle_fold(line);
            return;
        }
        let at = desk.inner.text.line_start(line);
        let main = desk.inner.carets.main();
        let from = if hand.held.shift { main.anchor } else { at };
        self.begin(desk, hand, Unit::Line, from, Vec::new());
    }

    fn press_text(&mut self, desk: &mut Desk, hand: Hand, caret: Caret, inside: bool, clicks: u32) {
        if clicks == 1
            && let Some(fold) = self.fold_under(desk, hand.at)
        {
            desk.inner.unfold(fold);
            return;
        }
        let Modifiers { shift, ctrl, alt } = hand.held;
        let carets = desk.inner.carets.all();
        if alt {
            let others = if ctrl { carets.to_vec() } else { Vec::new() };
            let from = self.column_under(desk, hand.at);
            self.pointing.drag = Some(Drag::Columns { from, others });
            return self.drag_to(desk, hand);
        }
        if inside && clicks == 1 && !shift && !ctrl {
            self.pointing.drag = Some(Drag::Carry { from: hand.at });
            return;
        }
        if ctrl && clicks == 1 {
            let same = carets.iter().position(|other| *other == caret);
            if let Some(index) = same.filter(|_| carets.len() > 1) {
                let carets = desk.inner.carets.without(index);
                return desk.inner.place(carets);
            }
        }
        let unit = match clicks {
            1 => Unit::Character,
            2 => Unit::Word,
            _ => Unit::Line,
        };
        let others = if ctrl { carets.to_vec() } else { Vec::new() };
        let from = if shift {
            desk.inner.carets.main().anchor
        } else {
            caret.head
        };
        self.begin(desk, hand, unit, from, others);
    }

    fn begin(&mut self, desk: &mut Desk, hand: Hand, unit: Unit, from: usize, others: Vec<Caret>) {
        self.pointing.drag = Some(Drag::Select {
            unit,
            from: Self::unit_around(desk, from, unit),
            others,
        });
        self.drag_to(desk, hand);
    }

    /// Follows the mouse with the left button down. Says whether it takes what is selected away, which
    /// is then up to whoever asked, and comes back with [`drop_text`](Self::drop_text) if at all.
    pub fn drag(&mut self, system: &mut TextSystem, hand: Hand) -> bool {
        self.pointing.over = Some(hand.at);
        match self.pointing.drag {
            None => return false,
            Some(Drag::Carry { from: [x, y] }) => {
                let away = (hand.at[0] - x).hypot(hand.at[1] - y) > SAME_PLACE;
                self.pointing.carried = away;
                self.pointing.drag.take_if(|_| away);
                return away;
            }
            Some(_) => {}
        }
        self.hold(hand);
        self.with(system, |view, desk| view.drag_to(desk, hand));
        self.dirty = true;
        false
    }

    /// Remembers where the mouse is, and when it came close to an edge.
    pub(super) fn hold(&mut self, hand: Hand) {
        self.pointing.hand = Some(hand);
        let away = self.past_edges(hand).is_some();
        self.pointing.scrolled = away.then(|| self.pointing.scrolled.unwrap_or_else(Instant::now));
    }

    fn drag_to(&mut self, desk: &mut Desk, hand: Hand) {
        let under = self.place_under(desk, hand.at);
        let column = self.column_under(desk, hand.at);
        let carets = match &mut self.pointing.drag {
            Some(Drag::Select { unit, from, others }) => {
                let to = Self::unit_around(desk, under.head, *unit);
                let mut caret = if to.start < from.start {
                    Caret::new(from.end, to.start)
                } else {
                    Caret::new(from.start, to.end.max(from.end))
                };
                if *unit == Unit::Character {
                    caret.ends_row = under.ends_row;
                }
                let mut all = others.clone();
                all.push(caret);
                all
            }
            Some(Drag::Columns { from, others }) => {
                let between = [*from, column];
                let mut all = others.clone();
                all.extend(self.columns_between(desk.inner, between));
                all
            }
            Some(Drag::Carry { .. }) | None => return,
        };
        let main = carets.len() - 1;
        desk.inner.place(Carets::new(carets, main));
        // The mouse says where to look, not the caret.
        self.seen.follow = desk.inner.follow;
        self.stop_blinking();
    }

    /// Does what a finger that touches a place is for, which is the one the pointer was at last.
    pub fn tap(&mut self, system: &mut TextSystem, held: Modifiers) -> Pressed {
        let Some(at) = self.pointing.over else {
            return Pressed::Left;
        };
        let pressed = self.press_button(system, Button::Left, Hand { at, held });
        self.release_button(system, false);
        pressed
    }

    /// Lets go of the left button, or stops what it did when something else takes the mouse. Says
    /// whether it was selecting.
    pub fn release_button(&mut self, system: &mut TextSystem, cancelled: bool) -> bool {
        self.pointing.scrolled = None;
        self.pointing.hand = None;
        let Some(drag) = self.pointing.drag.take() else {
            return false;
        };
        if let Drag::Carry { from } = drag
            && !cancelled
        {
            self.with(system, |view, desk| {
                let caret = view.place_under(desk, from);
                desk.inner.place(Carets::one(caret));
            });
        }
        !cancelled
    }

    /// How far past an edge a drag is, if it is.
    fn past_edges(&self, hand: Hand) -> Option<[f32; 2]> {
        let Self { metrics, .. } = self;
        let [width, height] = [metrics.width, metrics.height].map(|side| side / metrics.scale);
        let past = |at: f32, from: f32, to: f32| (at - from).min(0.0) + (at - to).max(0.0);
        let down = past(hand.at[1], EDGE, height - EDGE);
        let aside = if self.look.wrap {
            0.0
        } else {
            past(hand.at[0], metrics.gutter / metrics.scale, width - EDGE)
        };
        (down != 0.0 || aside != 0.0).then_some([aside, down])
    }

    /// Scrolls further while a drag is past an edge.
    pub(crate) fn scroll_along(&mut self, desk: &mut Desk) {
        let (Some(hand), Some(then)) = (self.pointing.hand, self.pointing.scrolled) else {
            return;
        };
        let Some([aside, down]) = self.past_edges(hand) else {
            return;
        };
        let now = Instant::now();
        let share = (now - then).as_secs_f32().min(0.1) * SPEED * self.metrics.scale;
        self.pointing.scrolled = Some(now);
        self.anchor.offset += down * share;
        self.stay_inside(desk);
        self.left = (self.left + aside * share).clamp(0.0, self.most_left());
        match self.pointing.drop {
            Some(_) => self.pointing.drop = Some(self.place_under(desk, hand.at)),
            None => self.drag_to(desk, hand),
        }
        self.dirty = true;
    }

    /// Adds a caret a row above or below the others.
    pub(crate) fn add_caret(&mut self, desk: &mut Desk, above: bool) {
        let all = desk.inner.carets.all();
        let edge = if above { all[0] } else { all[all.len() - 1] };
        let next = self.vertically(desk, edge, above, 1);
        desk.inner.place(desk.inner.carets.with(next));
    }
}
