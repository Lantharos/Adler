use adler_scene::{Button, Dragged, Pen, PointerEvent};
use adler_wayland::{DropKind, InputEvent, Key, PointerButton, SurfaceId, syms};

use crate::Event;
use crate::app::App;

/// Pointer movement or scrolling over a surface, joined together until that surface can show it.
pub(crate) struct Held {
    surface: SurfaceId,
    input: InputEvent,
}

impl Held {
    fn joins(&mut self, next: &InputEvent) -> bool {
        match (&mut self.input, next) {
            (
                InputEvent::PointerMoved { surface, x, y },
                InputEvent::PointerMoved {
                    surface: next_surface,
                    x: next_x,
                    y: next_y,
                },
            ) if surface == next_surface => (*x, *y) = (*next_x, *next_y),
            (
                InputEvent::Scroll { dx, dy, wheel },
                InputEvent::Scroll {
                    dx: next_dx,
                    dy: next_dy,
                    wheel: next_wheel,
                },
            ) if wheel == next_wheel => {
                *dx += next_dx;
                *dy += next_dy;
            }
            _ => return false,
        }
        true
    }
}

impl App {
    /// What would be taken of what is dragged, where it is now.
    pub(crate) fn drop_taken(&self) -> Option<DropKind> {
        self.scene.drop_taken().map(|dragged| match dragged {
            Dragged::Files => DropKind::Files,
            Dragged::Text => DropKind::Text,
        })
    }

    pub(crate) fn hold_or_input(&mut self, input: InputEvent, events: &mut Vec<Event>) {
        if self.held.as_mut().is_some_and(|held| held.joins(&input)) {
            return;
        }
        self.release_held(events);
        match self.surface_to_wait_for(&input) {
            Some(surface) => self.held = Some(Held { surface, input }),
            None => self.input(input, events, false),
        }
    }

    pub(crate) fn release_shown(&mut self, events: &mut Vec<Event>) {
        let waiting = self.held.as_ref().is_some_and(|held| {
            self.surfaces
                .get(&held.surface)
                .is_some_and(|shown| shown.frame_pending)
        });
        if !waiting {
            self.release_held(events);
        }
    }

    fn release_held(&mut self, events: &mut Vec<Event>) {
        if let Some(held) = self.held.take() {
            self.input(held.input, events, false);
        }
    }

    fn surface_to_wait_for(&self, input: &InputEvent) -> Option<SurfaceId> {
        if self.scene.inking() {
            return None;
        }
        match input {
            InputEvent::PointerMoved { .. } if self.scene.screen_under_pointer().is_some() => None,
            InputEvent::PointerMoved { surface, .. } => Some(*surface),
            InputEvent::Scroll { .. } => self.surface_of(self.scene.pointer_root()?),
            _ => None,
        }
    }

    pub(crate) fn input(&mut self, input: InputEvent, events: &mut Vec<Event>, agent: bool) {
        if matches!(
            input,
            InputEvent::PointerButton { .. } | InputEvent::Scroll { .. } | InputEvent::TouchHeld
        ) {
            self.settle_hover(agent, events);
        }
        if matches!(
            input,
            InputEvent::PointerButton { pressed: true, .. } | InputEvent::TouchHeld
        ) {
            events.extend(
                self.scene
                    .refresh_pointer_target()
                    .into_iter()
                    .map(Event::Pointer),
            );
        }
        if matches!(
            input,
            InputEvent::PointerButton { pressed: true, .. }
                | InputEvent::KeyPressed(_)
                | InputEvent::PointerLeft
        ) {
            self.glides[agent as usize] = None;
        }
        let Some(input) = self.screen_input(input) else {
            return;
        };
        let pointer = match input {
            InputEvent::Pen(pen) => {
                return self.scene.set_pen(pen.map(|pen| Pen {
                    pressure: pen.pressure,
                    eraser: pen.eraser,
                }));
            }
            InputEvent::PointerMoved { surface, x, y } => {
                let Some(shown) = self.surfaces.get(&surface) else {
                    return;
                };
                let root = shown.root;
                if shown.kind == crate::surfaces::Kind::Popup {
                    if self.aiming_at_submenu(surface, [x, y], agent) {
                        return;
                    }
                } else {
                    self.pending_hover[agent as usize] = None;
                }
                let bar_moved = !agent && self.bar_pointer_moved(surface, x, y);
                let pointer = self.scene.pointer_moved(root, x, y);
                let lifted = bar_moved
                    || self.scene.dragged()
                    || pointer
                        .iter()
                        .any(|event| matches!(event, PointerEvent::GiveFiles(_)));
                if !agent && lifted && self.holding_menu {
                    self.holding_menu = !self.close_held_menu(events);
                }
                pointer
            }
            InputEvent::PopupDone(id) => {
                if let Some(shown) = self.surfaces.get(&id)
                    && self.dismissed.insert(shown.root)
                {
                    events.push(Event::Dismissed(shown.root));
                }
                return;
            }
            InputEvent::PointerLeft => {
                self.pending_hover[agent as usize] = None;
                if !agent {
                    self.dismiss_press = false;
                    self.holding_menu = false;
                }
                self.scene.pointer_left()
            }
            InputEvent::PointerButton {
                button: PointerButton::Primary,
                pressed,
            } => {
                if !agent {
                    if pressed && self.close_menu_over_panel(events) {
                        self.dismiss_press = true;
                        return;
                    }
                    if pressed && let Some(popup) = self.popup_over_pointer_layer() {
                        self.dismiss_press = true;
                        let target = self.scene.press_hovered();
                        if popup.placement.parent_press {
                            events.push(Event::ParentPress(popup.root, target));
                        }
                        return;
                    }
                    if !pressed && std::mem::take(&mut self.holding_menu) {
                        self.cancel_bar_press();
                    }
                    if !pressed && std::mem::take(&mut self.dismiss_press) {
                        return self.scene.cancel_pointer_press();
                    }
                    self.bar_button(pressed);
                }
                self.scene.set_touching(self.window.touching() && !agent);
                self.scene.pointer_button(pressed)
            }
            InputEvent::TouchHeld => {
                let Some(menu) = self.bar_hold().or_else(|| self.scene.hold_menu()) else {
                    return;
                };
                self.holding_menu = true;
                self.scene.release_press();
                vec![menu]
            }
            InputEvent::PointerButton {
                button: PointerButton::Secondary,
                pressed: true,
            } => {
                if !agent {
                    self.close_menu_over_panel(events);
                }
                (!agent)
                    .then(|| self.bar_menu())
                    .flatten()
                    .or_else(|| self.scene.grab_button(Button::Right))
                    .or_else(|| self.scene.pointer_menu())
                    .into_iter()
                    .collect()
            }
            InputEvent::PointerButton {
                button: PointerButton::Middle,
                pressed: true,
            } => self
                .scene
                .grab_button(Button::Middle)
                .or_else(|| self.scene.pointer_middle())
                .into_iter()
                .collect(),
            InputEvent::PointerButton {
                button: button @ (PointerButton::Secondary | PointerButton::Middle),
                pressed: false,
            } => {
                let button = if button == PointerButton::Middle {
                    Button::Middle
                } else {
                    Button::Right
                };
                self.scene.release_button(button).into_iter().collect()
            }
            InputEvent::PointerButton {
                button: button @ (PointerButton::Back | PointerButton::Forward),
                pressed,
            } => {
                let key = Key {
                    agent,
                    keysym: if button == PointerButton::Back {
                        syms::XF86Back
                    } else {
                        syms::XF86Forward
                    },
                    code: 0,
                    base: None,
                    modifiers: Default::default(),
                    text: None,
                    repeat: false,
                };
                return events.push(if pressed {
                    Event::Key(key)
                } else {
                    Event::KeyReleased(key)
                });
            }
            InputEvent::WindowMenu { surface, x, y } => {
                self.window_menu(surface, x, y).into_iter().collect()
            }
            InputEvent::KeyPressed(key) => return events.push(Event::Key(key)),
            InputEvent::KeyReleased(key) => return events.push(Event::KeyReleased(key)),
            InputEvent::Modifiers(modifiers) => {
                self.modifiers = modifiers;
                return events.push(Event::Modifiers(modifiers));
            }
            InputEvent::Scroll {
                dx: 0.0, dy: 0.0, ..
            } => return,
            InputEvent::Scroll { dx, dy, wheel } => {
                return self.scroll_input([dx, dy], wheel, agent, events);
            }
            InputEvent::DropMoved {
                offered,
                surface,
                x,
                y,
            } => {
                let Some(shown) = self.surfaces.get(&surface) else {
                    return;
                };
                let kinds = [
                    offered.files.then_some(Dragged::Files),
                    offered.text.then_some(Dragged::Text),
                ];
                let offered: Vec<Dragged> = kinds.into_iter().flatten().collect();
                let events = self.scene.drop_moved(shown.root, [x, y], &offered);
                self.window.accept_drop(self.drop_taken(), agent);
                events
            }
            InputEvent::DropLeft => self.scene.drop_left(),
            InputEvent::FileSelection(available) => {
                return events.push(Event::FileSelection(available));
            }
            InputEvent::Pasted(asker, mime, text) => {
                return events.push(Event::Pasted(asker, mime, text));
            }
            InputEvent::Composed(composed) => return events.push(Event::Composed(composed)),
            InputEvent::FilesDropped(uris, internal) => {
                if let Some((node, position)) = self.scene.dropped() {
                    events.push(Event::Pointer(PointerEvent::FileHover(node, false)));
                    events.push(Event::Files(node, uris, position, internal));
                }
                return;
            }
            InputEvent::TextDropped(text, own) => {
                if let Some((node, place)) = self.scene.dropped() {
                    events.push(Event::TextDropped(node, text, place, own));
                }
                return;
            }
            InputEvent::PointerButton { .. }
            | InputEvent::RawKey { .. }
            | InputEvent::PointerMovedBy { .. } => return,
        };
        if pointer
            .iter()
            .any(|p| matches!(p, PointerEvent::GiveFiles(_) | PointerEvent::Pointer(..)))
        {
            self.agent_giving = agent;
        }
        for event in pointer {
            events.extend(self.screen_pointer(event).map(Event::Pointer));
        }
        if !agent {
            self.point_at_screen();
        }
        events.extend(
            self.scene
                .take_inked()
                .into_iter()
                .map(|(node, inked)| Event::Inked(node, inked)),
        );
    }
}
