use std::time::{Duration, Instant};

use wayland_client::protocol::wl_touch;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};

use crate::input::{InputEvent, PointerButton};
use crate::state::State;
use crate::surface::pane::SurfaceId;

const HOLD: Duration = Duration::from_millis(500);
const HOLD_SLOP: f32 = 10.0;

#[derive(Default)]
pub(crate) struct Touch {
    pub(crate) proxy: Option<wl_touch::WlTouch>,
    finger: Option<i32>,
    hold: Option<Hold>,
}

struct Hold {
    until: Instant,
    at: (f32, f32),
}

impl Touch {
    pub(crate) fn down(&self) -> bool {
        self.finger.is_some()
    }

    pub(crate) fn next_hold(&self) -> Option<Instant> {
        self.hold.as_ref().map(|hold| hold.until)
    }

    pub(crate) fn fire_hold(&mut self, now: Instant, events: &mut Vec<InputEvent>) {
        if self.hold.take_if(|hold| hold.until <= now).is_some() {
            events.push(InputEvent::TouchHeld);
        }
    }

    pub(crate) fn remove(&mut self) {
        if let Some(proxy) = std::mem::take(self).proxy
            && proxy.version() >= 3
        {
            proxy.release();
        }
    }
}

fn primary(pressed: bool) -> InputEvent {
    InputEvent::PointerButton {
        button: PointerButton::Primary,
        pressed,
    }
}

impl Dispatch<wl_touch::WlTouch, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_touch::WlTouch,
        event: wl_touch::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_touch::Event::Down {
                serial,
                surface,
                id,
                x,
                y,
                ..
            } => {
                let at = (x as f32, y as f32);
                if state.touch.finger.replace(id).is_some() {
                    state.touch.hold = None;
                    state.input.push(primary(false));
                } else {
                    state.touch.hold = Some(Hold {
                        until: Instant::now() + HOLD,
                        at,
                    });
                }
                state.last_serial = serial;
                state.pointer_surface = state
                    .surface_ids
                    .get(&surface.id())
                    .copied()
                    .unwrap_or(SurfaceId::MAIN);
                state.input.push(InputEvent::PointerMoved {
                    surface: state.pointer_surface,
                    x: at.0,
                    y: at.1,
                });
                state.input.push(primary(true));
            }
            wl_touch::Event::Motion { id, x, y, .. } if state.touch.finger == Some(id) => {
                let (x, y) = (x as f32, y as f32);
                state
                    .touch
                    .hold
                    .take_if(|hold| (x - hold.at.0).hypot(y - hold.at.1) >= HOLD_SLOP);
                state.input.push(InputEvent::PointerMoved {
                    surface: state.pointer_surface,
                    x,
                    y,
                });
            }
            wl_touch::Event::Up { id, .. } if state.touch.finger == Some(id) => {
                state.touch.finger = None;
                state.touch.hold = None;
                state.input.push(primary(false));
                state.input.push(InputEvent::PointerLeft);
            }
            wl_touch::Event::Cancel if state.touch.finger.take().is_some() => {
                state.touch.hold = None;
                state.input.push(InputEvent::PointerLeft);
                state.input.push(primary(false));
            }
            _ => {}
        }
    }
}
