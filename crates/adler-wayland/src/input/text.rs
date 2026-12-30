use std::ops::Range;

use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop};
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3;
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::{
    self, ContentHint, ContentPurpose, ZwpTextInputV3,
};

use crate::input::InputEvent;
use crate::state::State;
use crate::surface::pane::SurfaceId;

const LONGEST_SURROUNDING: usize = 4000;

/// The text field that has the keyboard. Positions in it count UTF-16 units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextField {
    pub surface: SurfaceId,
    pub text: String,
    pub caret: usize,
    pub anchor: usize,
    pub secret: bool,
    /// Where the caret is on the surface, for the input method's own window.
    pub place: [i32; 4],
}

/// What an input method did, to apply in this order. Lengths and positions count UTF-16 units.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Composed {
    pub before: usize,
    pub after: usize,
    pub commit: String,
    pub preedit: String,
    /// The part of `preedit` to show as selected, or its caret when empty. Without one the caret is hidden.
    pub marked: Option<Range<usize>>,
}

#[derive(Clone, PartialEq, Eq)]
struct Surrounding {
    text: String,
    caret: usize,
    anchor: usize,
}

impl Surrounding {
    /// As much of the field around the caret as the protocol carries, in bytes.
    fn new(field: &TextField) -> Self {
        let caret = byte_at(&field.text, field.caret);
        let anchor = byte_at(&field.text, field.anchor);
        let first = floor(&field.text, caret.saturating_sub(LONGEST_SURROUNDING / 2));
        let last = floor(
            &field.text,
            field.text.len().min(first + LONGEST_SURROUNDING),
        );
        Self {
            text: field.text[first..last].to_owned(),
            caret: caret - first,
            anchor: anchor.clamp(first, last) - first,
        }
    }

    fn units(&self, range: Range<usize>) -> usize {
        let range = floor(&self.text, range.start)..floor(&self.text, range.end);
        units(&self.text[range])
    }
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

fn floor(text: &str, byte: usize) -> usize {
    text.floor_char_boundary(byte)
}

fn byte_at(text: &str, unit: usize) -> usize {
    let mut seen = 0;
    text.char_indices()
        .find(|(_, character)| {
            let reached = seen >= unit;
            seen += character.len_utf16();
            reached
        })
        .map_or(text.len(), |(byte, _)| byte)
}

pub(crate) struct TextInput {
    input: ZwpTextInputV3,
    entered: Option<SurfaceId>,
    field: Option<TextField>,
    sent: Option<(Surrounding, bool, [i32; 4])>,
    pending: Pending,
}

#[derive(Default)]
struct Pending {
    before: usize,
    after: usize,
    commit: String,
    preedit: String,
    marked: Option<Range<usize>>,
}

impl TextInput {
    pub(crate) fn new(
        manager: &ZwpTextInputManagerV3,
        seat: &WlSeat,
        qh: &QueueHandle<State>,
    ) -> Self {
        Self {
            input: manager.get_text_input(seat, qh, ()),
            entered: None,
            field: None,
            sent: None,
            pending: Pending::default(),
        }
    }

    pub(crate) fn set(&mut self, field: Option<TextField>) {
        if self.field != field {
            self.field = field;
            self.send();
        }
    }

    fn send(&mut self) {
        let Some(entered) = self.entered else {
            return;
        };
        let Some(field) = self.field.as_ref().filter(|field| field.surface == entered) else {
            if self.sent.take().is_some() {
                self.input.disable();
                self.input.commit();
            }
            return;
        };
        let surrounding = Surrounding::new(field);
        let next = (surrounding, field.secret, field.place);
        if self.sent.as_ref() == Some(&next) {
            return;
        }
        let (surrounding, secret, [x, y, width, height]) = &next;
        if self.sent.as_ref().is_none_or(|sent| sent.1 != *secret) {
            self.input.enable();
            let (hint, purpose) = if *secret {
                (
                    ContentHint::HiddenText | ContentHint::SensitiveData,
                    ContentPurpose::Password,
                )
            } else {
                (ContentHint::None, ContentPurpose::Normal)
            };
            self.input.set_content_type(hint, purpose);
        }
        if !secret {
            self.input.set_surrounding_text(
                surrounding.text.clone(),
                surrounding.caret as i32,
                surrounding.anchor as i32,
            );
        }
        self.input.set_cursor_rectangle(*x, *y, *width, *height);
        self.input.commit();
        self.sent = Some(next);
    }

    fn done(&mut self) -> Composed {
        let Pending {
            before,
            after,
            commit,
            preedit,
            marked,
        } = std::mem::take(&mut self.pending);
        let (before, after) = self.sent.as_ref().map_or((0, 0), |(around, ..)| {
            let caret = around.caret;
            (
                around.units(caret.saturating_sub(before)..caret),
                around.units(caret..(caret + after).min(around.text.len())),
            )
        });
        let unit = |byte| units(&preedit[..floor(&preedit, byte)]);
        Composed {
            before,
            after,
            marked: marked.map(|range| unit(range.start)..unit(range.end)),
            commit,
            preedit,
        }
    }
}

impl Dispatch<ZwpTextInputV3, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwpTextInputV3,
        event: zwp_text_input_v3::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(text) = &mut state.text else {
            return;
        };
        match event {
            zwp_text_input_v3::Event::Enter { surface } => {
                text.entered = state.surface_ids.get(&surface.id()).copied();
                text.sent = None;
                text.send();
            }
            zwp_text_input_v3::Event::Leave { .. } => {
                text.entered = None;
                text.sent = None;
                text.pending = Pending::default();
                state.input.push(InputEvent::Composed(Composed::default()));
            }
            zwp_text_input_v3::Event::PreeditString {
                text: preedit,
                cursor_begin,
                cursor_end,
            } => {
                text.pending.preedit = preedit.unwrap_or_default();
                text.pending.marked = usize::try_from(cursor_begin)
                    .ok()
                    .zip(usize::try_from(cursor_end).ok())
                    .map(|(begin, end)| begin.min(end)..begin.max(end));
            }
            zwp_text_input_v3::Event::CommitString { text: commit } => {
                text.pending.commit = commit.unwrap_or_default();
            }
            zwp_text_input_v3::Event::DeleteSurroundingText {
                before_length,
                after_length,
            } => {
                text.pending.before = before_length as usize;
                text.pending.after = after_length as usize;
            }
            zwp_text_input_v3::Event::Done { .. } => {
                let composed = text.done();
                state.input.push(InputEvent::Composed(composed));
            }
            _ => {}
        }
    }
}

delegate_noop!(State: ZwpTextInputManagerV3);

#[cfg(test)]
mod tests {
    use super::*;

    fn field(text: &str, caret: usize) -> TextField {
        TextField {
            surface: SurfaceId::MAIN,
            text: text.into(),
            caret,
            anchor: caret,
            secret: false,
            place: [0; 4],
        }
    }

    #[test]
    fn positions_survive_characters_of_every_width() {
        let around = Surrounding::new(&field("ë😀漢x", 4));
        assert_eq!(around.caret, "ë😀漢".len());
        assert_eq!(around.units(2..around.caret), 3);
    }

    #[test]
    fn long_text_keeps_what_is_around_the_caret() {
        let around = Surrounding::new(&field(&"漢".repeat(5000), 2500));
        assert!(around.text.len() <= LONGEST_SURROUNDING);
        assert_eq!(around.caret % 3, 0);
        assert!(around.caret > 1000 && around.text.len() - around.caret > 1000);
    }
}
