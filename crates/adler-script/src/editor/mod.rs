//! Documents and the views that edit them, as far as a script has to do with them.

mod documents;
mod look;
mod natives;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use adler_edit::{Document, Hand, Modifiers, Pressed, Scrolled, Shape, View};
use adler_scene::{Fonts, Node, PointerAction, PointerEvent, ReadPlace, Scene};
use smallvec::smallvec;

use crate::desktop::{Cursor, EditedText, Request, Requests};
use crate::{Error, Script};
pub(crate) use documents::Documents;
pub(crate) use look::EditorProps;
pub(crate) use natives::natives;

struct Editor {
    view: Rc<RefCell<View>>,
    /// Whether the script wants to know how far it is scrolled, and what it was told last.
    follows: bool,
    told: Option<Scrolled>,
}

/// The views in an interface that edit documents.
#[derive(Default)]
pub(crate) struct Editors {
    all: HashMap<u32, Editor>,
    /// The one that gets what is typed.
    focused: Option<u32>,
    held: Modifiers,
    cursor: Option<Shape>,
}

impl Editors {
    pub(crate) fn remove(&mut self, id: u32) {
        self.all.remove(&id);
        self.focused.take_if(|focused| *focused == id);
    }
}

impl Script {
    pub(crate) fn editors(&mut self) -> &mut Editors {
        self.isolate
            .get_slot_mut::<Editors>()
            .expect("set at startup")
    }

    fn fonts(&self) -> Fonts {
        self.isolate
            .get_slot::<Fonts>()
            .expect("set at startup")
            .clone()
    }

    fn ask(&mut self, request: Request) {
        self.isolate
            .get_slot_mut::<Requests>()
            .expect("set at startup")
            .0
            .push(request);
    }

    fn editor_at(&mut self, node: Node) -> Option<(u32, Rc<RefCell<View>>)> {
        let id = *self.ids.get(&node)?;
        Some((id, self.editors().all.get(&id)?.view.clone()))
    }

    pub(crate) fn set_editor(&mut self, scene: &mut Scene, id: u32, props: EditorProps) {
        let Some(&node) = self.nodes.get(&id) else {
            return;
        };
        let EditorProps {
            document,
            look,
            follows,
        } = props;
        let shown = Document::numbered(document);
        match &shown {
            Some(document) => self
                .isolate
                .get_slot::<Documents>()
                .expect("set at startup")
                .listen_to(document),
            None => eprintln!(
                "adler: an editor shows document {document}, which is closed. Keep a Document for as long as it is on screen"
            ),
        }
        let editor = self.editors().all.entry(id).or_insert_with(|| {
            let view = Rc::<RefCell<View>>::default();
            scene.set_drawing(node, view.clone());
            Editor {
                view,
                follows,
                told: None,
            }
        });
        editor.follows = follows;
        let mut view = editor.view.borrow_mut();
        view.set_document(shown);
        view.set_look(look);
    }

    pub(crate) fn focus_editor(&mut self, id: u32, focused: bool, blinking: bool) {
        let editors = self.editors();
        if focused {
            editors.focused = Some(id);
        } else {
            editors.focused.take_if(|now| *now == id);
        }
        if let Some(editor) = editors.all.get(&id) {
            let mut view = editor.view.borrow_mut();
            view.set_focused(focused);
            view.set_blinking(blinking);
        }
    }

    /// Draws the editors again that show something else now.
    pub(crate) fn redraw_editors(&mut self, scene: &mut Scene) {
        let changed: Vec<u32> = self
            .editors()
            .all
            .iter()
            .filter(|(_, editor)| editor.view.borrow().changed())
            .map(|(&id, _)| id)
            .collect();
        for node in changed.iter().filter_map(|id| self.nodes.get(id)) {
            scene.redraw(*node);
        }
    }

    /// Tells the script how far its editors are scrolled. Says whether it told it anything.
    pub fn report_scrolled(&mut self) -> Result<bool, Error> {
        let mut news = Vec::new();
        for (&id, editor) in &mut self.editors().all {
            let now = editor.view.borrow().scrolled();
            if editor.follows && now != editor.told {
                editor.told = now;
                news.extend(now.map(|now| (id, now)));
            }
        }
        for &(id, now) in &news {
            let Some(&node) = self.nodes.get(&id) else {
                continue;
            };
            let Scrolled {
                top,
                height,
                left,
                width,
                room: [across, down],
            } = now;
            self.dispatch(node, "scrolled", &[top, height, left, width, across, down])?;
        }
        Ok(!news.is_empty())
    }

    pub(crate) fn caret_blinks_at(&self) -> Option<Instant> {
        let editors = self.isolate.get_slot::<Editors>().expect("set at startup");
        let focused = editors.all.get(&editors.focused?)?;
        focused.view.borrow().blinks_at()
    }

    pub(crate) fn blink_caret(&mut self, now: Instant) {
        let editors = self.editors();
        if let Some(editor) = editors.focused.and_then(|id| editors.all.get(&id)) {
            editor.view.borrow_mut().blink(now);
        }
    }

    pub(crate) fn hold_modifiers(&mut self, [shift, ctrl, alt]: [bool; 3]) {
        self.editors().held = Modifiers { shift, ctrl, alt };
    }

    /// Lets an editor have what the pointer does on it. Gives back what it has no use for.
    pub(crate) fn point_editor(
        &mut self,
        event: PointerEvent,
    ) -> Result<Option<PointerEvent>, Error> {
        let (PointerEvent::Scroll(node, ..)
        | PointerEvent::Pointer(node, ..)
        | PointerEvent::Hover(node, _)
        | PointerEvent::TextHover(node, _)
        | PointerEvent::Click(node)) = event
        else {
            return Ok(Some(event));
        };
        let Some((id, view)) = self.editor_at(node) else {
            return Ok(Some(event));
        };
        let fonts = self.fonts();
        let held = self.editors().held;
        let (mut pressed, mut selected, mut carried) = (None, false, false);
        {
            let (mut view, system) = (view.borrow_mut(), &mut *fonts.borrow_mut());
            match event {
                PointerEvent::Scroll(_, delta, _) => {
                    view.scroll_by(system, delta);
                }
                PointerEvent::Hover(_, false) => view.hover(None),
                PointerEvent::TextHover(_, at) => view.hold_text(system, at),
                PointerEvent::Click(_) => pressed = Some(view.tap(system, held)),
                PointerEvent::Pointer(_, action, at) => {
                    let hand = Hand { at, held };
                    match action {
                        PointerAction::Moved => {
                            view.hover(Some(at));
                            carried = view.drag(system, hand);
                        }
                        PointerAction::Pressed(button) => {
                            pressed = Some(view.press_button(system, button, hand));
                        }
                        PointerAction::Released(_) => {
                            selected = view.release_button(system, false);
                        }
                        PointerAction::Cancelled => {
                            view.release_button(system, true);
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(document) = self.document_of(id).filter(|_| selected || carried) {
            let selection = document.selection();
            self.ask(if carried {
                Request::GiveText(selection)
            } else {
                Request::OfferSelected(selection)
            });
        }
        let over = !matches!(event, PointerEvent::Hover(_, false));
        self.show_cursor(over.then(|| view.borrow().cursor()));
        let Some(pressed) = pressed else {
            return Ok(None);
        };
        self.dispatch(node, "press", &[])?;
        match pressed {
            Pressed::Menu => {
                if let PointerEvent::Pointer(_, _, at) = event {
                    self.dispatch(node, "menu", &at)?;
                }
            }
            Pressed::PasteSelected => {
                if let Some(document) = self.document_of(id) {
                    self.ask(Request::PasteSelected(document.number()));
                }
            }
            _ => {}
        }
        Ok(None)
    }

    fn show_cursor(&mut self, shape: Option<Shape>) {
        let editors = self.editors();
        if editors.cursor == shape {
            return;
        }
        editors.cursor = shape;
        self.ask(Request::Cursor(match shape {
            Some(Shape::Text) => Cursor::Text,
            Some(Shape::Finger) => Cursor::Pointer,
            Some(Shape::Cross) => Cursor::Crosshair,
            Some(Shape::Arrow) | None => Cursor::Default,
        }));
    }

    /// Puts in text that a document asked for with [`Request::PasteText`] or [`Request::PasteSelected`].
    pub fn pasted_text(&self, document: u32, text: &str) {
        if let Some(document) = Document::numbered(document) {
            document.paste(text);
        }
    }

    /// Gives an editor text that was dropped on it. `own` says whether it came from this program.
    pub fn text_dropped(&mut self, node: Node, text: &str, at: [f32; 2], own: bool) {
        let held = self.editors().held;
        if let Some((_, view)) = self.editor_at(node) {
            let fonts = self.fonts();
            let hand = Hand { at, held };
            view.borrow_mut()
                .drop_text(&mut fonts.borrow_mut(), text, hand, own);
        }
    }

    fn document_of(&mut self, id: u32) -> Option<Document> {
        let editor = self.editors().all.get(&id)?;
        editor.view.borrow().document().cloned()
    }

    fn typed_in(&self) -> Option<(u32, Document)> {
        let editors = self.isolate.get_slot::<Editors>().expect("set at startup");
        let id = editors.focused?;
        let document = editors.all.get(&id)?.view.borrow().document().cloned()?;
        Some((id, document))
    }

    /// The text around the caret of the editor that gets what is typed, for an input method.
    pub fn edited_document(&self) -> Option<EditedText> {
        let (node, document) = self.typed_in()?;
        let around = document.around_caret()?;
        Some(EditedText {
            node,
            text: around.text,
            caret: around.caret,
            anchor: around.anchor,
            secret: false,
        })
    }

    /// Gives an input method's text to the editor that has the keyboard. Says whether there is one.
    pub(crate) fn compose_document(
        &mut self,
        erased: [usize; 2],
        commit: &str,
        preedit: &str,
        marked: Option<std::ops::Range<usize>>,
    ) -> bool {
        let Some((_, document)) = self.typed_in() else {
            return false;
        };
        document.compose(erased, commit, preedit, marked);
        true
    }

    /// Selects what a screen reader asked for, if it is in an editor. Says whether it is.
    pub fn select_read(&mut self, node: Node, places: [ReadPlace; 2]) -> bool {
        let Some((_, view)) = self.editor_at(node) else {
            return false;
        };
        view.borrow_mut().select_read(places);
        true
    }

    /// Puts text in the place of what is selected, if that is an editor. Says whether it is.
    pub fn replace_read(&mut self, node: Node, text: &str) -> bool {
        let Some((id, _)) = self.editor_at(node) else {
            return false;
        };
        if let Some(document) = self.document_of(id) {
            document.insert(text);
        }
        true
    }

    /// Tells the script what is new about the documents it follows. Says whether there was anything.
    pub fn report_documents(&mut self) -> Result<bool, Error> {
        let documents = self
            .isolate
            .get_slot_mut::<Documents>()
            .expect("set at startup");
        let (states, suggestions) = documents.news();
        let any = !states.is_empty() || !suggestions.is_empty();
        for (number, state) in states {
            self.call("documentState", |scope| {
                let state = crate::runtime::parse_json_or_null(scope, &state);
                smallvec![v8::Integer::new_from_unsigned(scope, number).into(), state,]
            })?;
        }
        for (ask, words) in suggestions {
            self.call("suggested", |scope| {
                let words: Vec<v8::Local<v8::Value>> = words
                    .iter()
                    .map(|word| {
                        v8::String::new(scope, word)
                            .expect("a word is short")
                            .into()
                    })
                    .collect();
                smallvec![
                    v8::Integer::new_from_unsigned(scope, ask).into(),
                    v8::Array::new_with_elements(scope, &words).into(),
                ]
            })?;
        }
        Ok(any)
    }
}
