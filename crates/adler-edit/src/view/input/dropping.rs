use adler_scene::TextSystem;

use super::keys::Modifiers;
use super::pointer::Hand;
use crate::view::View;

impl View {
    /// Shows where text would go that is held over a place, or stops that.
    pub fn hold_text(&mut self, system: &mut TextSystem, at: Option<[f32; 2]>) {
        self.dirty = true;
        let Some(at) = at else {
            self.pointing.drop = None;
            self.pointing.hand = None;
            self.pointing.scrolled = None;
            return;
        };
        self.hold(Hand {
            at,
            held: Modifiers::default(),
        });
        let place = self.with(system, |view, desk| {
            let place = view.place_under(desk, at);
            (!desk.inner.manners.read_only).then_some(place)
        });
        self.pointing.drop = place.flatten();
    }

    /// Takes text that was dropped at a place. If it is what was selected here it moves, unless it is to
    /// be a copy. `own` says whether it was dragged out of this program.
    pub fn drop_text(&mut self, system: &mut TextSystem, text: &str, hand: Hand, own: bool) {
        let moves = std::mem::take(&mut self.pointing.carried) && own;
        self.hold_text(system, None);
        self.with(system, |view, desk| {
            let to = view.place_under(desk, hand.at).head;
            if desk.inner.manners.read_only {
                return;
            }
            if moves {
                desk.inner.drop_selected(to, hand.held.ctrl);
            } else {
                desk.inner.drop_text(to, text);
            }
        });
    }
}
