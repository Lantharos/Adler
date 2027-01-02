//! Screens of other systems inside a window: what they show, and the keyboard and pointer going
//! back to them. Pressing one hands it the keyboard, until its program or another press takes it
//! away.

use std::collections::HashMap;

use adler_scene::{Node, PointerAction, PointerEvent, Region, ScreenBuffer, ShownScreen};
use adler_wayland::{InputEvent, PointerButton, PointerPicture, SurfaceId};

use crate::app::App;

const WHEEL_NOTCH: f32 = 120.0;
const PIXELS_PER_NOTCH: f32 = 48.0;

/// A pointer another system draws, in its own pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenCursor {
    pub width: u32,
    pub height: u32,
    pub hotspot: (i32, i32),
    pub premultiplied_rgba: Vec<u8>,
}

pub enum ScreenChange {
    /// Another buffer takes the place of what was shown, or nothing does.
    Shown(Option<ScreenBuffer>),
    /// A part of the buffer was drawn again.
    Drawn(Region),
    /// The pointer over the screen, which is hidden without one.
    Cursor(Option<ScreenCursor>),
    /// Whether the screen wants to know how the mouse moves rather than where the pointer is.
    Moves(bool),
    /// Gives it the keyboard and pointer, as pressing it does.
    Hold,
    /// Takes the keyboard and pointer back.
    LetGo,
}

pub struct ScreenUpdate {
    pub screen: u32,
    pub change: ScreenChange,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScreenEvent {
    /// How many pixels there is room for, and how many of them are a pixel of the interface.
    Room {
        width: u32,
        height: u32,
        scale: f32,
    },
    Visible(bool),
    /// The last thing that was drawn is being shown, so the next can come.
    Presented,
    /// Whether it has the keyboard and pointer.
    Held(bool),
    Key {
        code: u32,
        pressed: bool,
    },
    /// Where the pointer is, in the screen's pixels.
    Moved([f32; 2]),
    MovedBy([f32; 2]),
    Button {
        code: u32,
        pressed: bool,
    },
    /// How many notches the wheel turned to the right and down.
    Scrolled([f32; 2]),
}

#[derive(Default)]
struct Known {
    visible: bool,
    room: Option<(u32, u32, f32)>,
    cursor: Option<ScreenCursor>,
    draws_cursor: bool,
    moves: bool,
}

#[derive(Default)]
pub(crate) struct Screens {
    known: HashMap<u32, Known>,
    held: Option<(Node, u32)>,
    cursor: Option<(u32, f32)>,
    events: Vec<(u32, ScreenEvent)>,
    handed: Vec<(Node, bool)>,
    pub(crate) away: bool,
}

impl App {
    pub fn change_screen(&mut self, ScreenUpdate { screen, change }: ScreenUpdate) {
        match change {
            ScreenChange::Shown(buffer) => self.scene.show_screen(screen, buffer),
            ScreenChange::Drawn(region) => self.scene.redraw_screen(screen, region),
            ScreenChange::Cursor(cursor) => {
                let known = self.screens.known.entry(screen).or_default();
                known.draws_cursor = true;
                known.cursor = cursor;
                self.screens.cursor = None;
                self.point_at_screen();
            }
            ScreenChange::Moves(moves) => {
                self.screens.known.entry(screen).or_default().moves = moves;
                if self.screens.held.is_some_and(|(_, held)| held == screen) {
                    self.window.lock_pointer(moves);
                }
                self.screens.cursor = None;
                self.point_at_screen();
            }
            ScreenChange::Hold => {
                let shown = self
                    .scene
                    .shown_screens()
                    .find(|shown| shown.view.screen == screen && shown.visible);
                if let Some(shown) = shown {
                    self.hold(shown.node, screen);
                }
            }
            ScreenChange::LetGo => {
                if self.screens.held.is_some_and(|(_, held)| held == screen) {
                    self.let_go();
                }
            }
        }
    }

    /// What happened to the screens since the last call.
    pub fn take_screen_events(&mut self) -> Vec<(u32, ScreenEvent)> {
        std::mem::take(&mut self.screens.events)
    }

    /// The views that got the keyboard and pointer for their screen, or lost them.
    pub(crate) fn take_handed(&mut self) -> Vec<(Node, bool)> {
        std::mem::take(&mut self.screens.handed)
    }

    fn hold(&mut self, node: Node, screen: u32) {
        if self.screens.held == Some((node, screen)) {
            return;
        }
        self.let_go();
        self.screens.held = Some((node, screen));
        self.window.take_keys(true);
        self.window.lock_pointer(self.moves(screen));
        self.screens.events.push((screen, ScreenEvent::Held(true)));
        self.screens.handed.push((node, true));
    }

    pub(crate) fn let_go(&mut self) {
        if let Some((node, screen)) = self.screens.held.take() {
            self.window.take_keys(false);
            self.window.lock_pointer(false);
            self.screens.events.push((screen, ScreenEvent::Held(false)));
            self.screens.handed.push((node, false));
        }
    }

    fn moves(&self, screen: u32) -> bool {
        self.screens
            .known
            .get(&screen)
            .is_some_and(|known| known.moves)
    }

    /// Passes input on to a screen, or gives it back for the interface to handle.
    pub(crate) fn screen_input(&mut self, input: InputEvent) -> Option<InputEvent> {
        let event = match input {
            InputEvent::RawKey { code, pressed } => ScreenEvent::Key { code, pressed },
            InputEvent::PointerMovedBy { dx, dy } => ScreenEvent::MovedBy([dx, dy]),
            InputEvent::PointerButton { button, pressed } => {
                let under = self.scene.screen_under_pointer();
                if pressed && under.is_none() {
                    self.let_go();
                }
                let extra = matches!(
                    button,
                    PointerButton::Back | PointerButton::Forward | PointerButton::Other(_)
                );
                let Some((_, screen)) = under.filter(|_| extra) else {
                    return Some(input);
                };
                let code = button.code();
                self.screens
                    .events
                    .push((screen, ScreenEvent::Button { code, pressed }));
                return None;
            }
            input => return Some(input),
        };
        if let Some((_, screen)) = self.screens.held {
            self.screens.events.push((screen, event));
        }
        None
    }

    /// Passes on what the pointer did to a screen, or gives it back for the interface to handle.
    pub(crate) fn screen_pointer(&mut self, event: PointerEvent) -> Option<PointerEvent> {
        let (PointerEvent::Pointer(node, ..) | PointerEvent::Scroll(node, ..)) = event else {
            return Some(event);
        };
        let Some(screen) = self.scene.screen_of(node) else {
            return Some(event);
        };
        let passed = match event {
            PointerEvent::Scroll(_, delta, wheel) => {
                let notch = if wheel { WHEEL_NOTCH } else { PIXELS_PER_NOTCH };
                ScreenEvent::Scrolled(delta.map(|by| by / notch))
            }
            PointerEvent::Pointer(_, PointerAction::Moved, at) => {
                match self.scene.on_screen(node, at) {
                    Some(at) if !self.moves(screen) => ScreenEvent::Moved(at),
                    _ => return None,
                }
            }
            PointerEvent::Pointer(_, PointerAction::Pressed(button), _) => {
                self.hold(node, screen);
                ScreenEvent::Button {
                    code: code(button),
                    pressed: true,
                }
            }
            PointerEvent::Pointer(_, PointerAction::Released(button), _) => ScreenEvent::Button {
                code: code(button),
                pressed: false,
            },
            _ => return None,
        };
        self.screens.events.push((screen, passed));
        None
    }

    /// Makes the pointer the one of the screen it's over.
    pub(crate) fn point_at_screen(&mut self) {
        let over = self
            .scene
            .screen_under_pointer()
            .and_then(|(node, screen)| {
                let known = self.screens.known.get(&screen)?;
                (known.draws_cursor || known.moves)
                    .then(|| (screen, self.scene.screen_scale(node).unwrap_or(1.0)))
            });
        if self.screens.cursor == over {
            return;
        }
        self.screens.cursor = over;
        let Some((screen, scale)) = over else {
            self.window.drop_own_cursor();
            return;
        };
        let known = &self.screens.known[&screen];
        match known.cursor.as_ref().filter(|_| !known.moves) {
            Some(cursor) => {
                let scaled = |length: i32| (length as f32 * scale).round() as i32;
                let side = |length: u32| scaled(length as i32).max(1);
                self.window.set_own_cursor(
                    Some(&PointerPicture {
                        width: cursor.width,
                        height: cursor.height,
                        premultiplied_rgba: &cursor.premultiplied_rgba,
                    }),
                    (side(cursor.width), side(cursor.height)),
                    (scaled(cursor.hotspot.0), scaled(cursor.hotspot.1)),
                );
            }
            None => self.window.set_own_cursor(None, (1, 1), (0, 0)),
        }
    }

    pub(crate) fn screens_presented(&mut self, screens: impl IntoIterator<Item = u32>) {
        self.screens.events.extend(
            screens
                .into_iter()
                .map(|screen| (screen, ScreenEvent::Presented)),
        );
    }

    /// Notices screens that came, went or got another size.
    pub(crate) fn follow_screens(&mut self) {
        let shown: Vec<ShownScreen> = self.scene.shown_screens().collect();
        if shown.is_empty() && self.screens.known.is_empty() {
            return;
        }
        if let Some((node, _)) = self.screens.held
            && !shown.iter().any(|view| view.node == node)
        {
            self.let_go();
        }
        for &ShownScreen { view, .. } in &shown {
            self.screens.known.entry(view.screen).or_default();
        }
        let scale = self.window.scale(SurfaceId::MAIN);
        for (&screen, known) in &mut self.screens.known {
            let mut views = shown.iter().filter(|shown| shown.view.screen == screen);
            let visible = !self.screens.away && views.clone().any(|shown| shown.visible);
            if let Some(fitting) = views.find(|shown| shown.view.fits) {
                let [width, height] = fitting.room.map(|side| (side * scale).round() as u32);
                let room = (width, height, scale);
                if width > 0 && height > 0 && known.room.replace(room) != Some(room) {
                    self.screens.events.push((
                        screen,
                        ScreenEvent::Room {
                            width,
                            height,
                            scale,
                        },
                    ));
                }
            }
            if std::mem::replace(&mut known.visible, visible) != visible {
                self.screens
                    .events
                    .push((screen, ScreenEvent::Visible(visible)));
            }
        }
        self.screens
            .known
            .retain(|screen, _| shown.iter().any(|shown| shown.view.screen == *screen));
        self.point_at_screen();
    }
}

fn code(button: adler_scene::Button) -> u32 {
    match button {
        adler_scene::Button::Left => PointerButton::Primary,
        adler_scene::Button::Middle => PointerButton::Middle,
        adler_scene::Button::Right => PointerButton::Secondary,
    }
    .code()
}
