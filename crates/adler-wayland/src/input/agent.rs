use super::{InputEvent, PointerButton, keyboard::Keyboard};
use crate::{state::State, surface::pane::SurfaceId};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    protocol::{wl_keyboard, wl_pointer, wl_seat},
};

pub(crate) struct Agent;
#[derive(Default)]
pub(crate) struct Devices {
    pub(crate) keyboard: Keyboard,
    pub(crate) focus: Option<SurfaceId>,
    pub(crate) pointer: Option<SurfaceId>,
    scroll: super::pointing::scroll::ScrollAxes,
    pub(crate) serial: u32,
    pub(crate) drops: Option<super::transfer::drop::Drops>,
    pub(crate) given: Option<super::transfer::give::Given>,
}

impl Dispatch<wl_seat::WlSeat, Agent> for State {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &Agent,
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Name { name } = event {
            if name == "seat-agent" {
                seat.get_pointer(q, Agent);
                seat.get_keyboard(q, Agent);
                if let Some(drops) = &state.drops {
                    let device = drops.manager.get_data_device(seat, q, ());
                    state.agent.drops = Some(super::transfer::drop::Drops::new(
                        drops.manager.clone(),
                        device,
                    ));
                }
            } else if seat.version() >= 5 {
                seat.release()
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, Agent> for State {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &Agent,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_pointer::Event::*;
        let pointer = &mut state.agent.pointer;
        let input = match event {
            Enter {
                surface,
                surface_x,
                surface_y,
                ..
            } => {
                *pointer = state.surface_ids.get(&surface.id()).copied();
                let Some(surface) = *pointer else { return };
                InputEvent::PointerMoved {
                    surface,
                    x: surface_x as f32,
                    y: surface_y as f32,
                }
            }
            Motion {
                surface_x,
                surface_y,
                ..
            } => {
                let Some(surface) = *pointer else { return };
                InputEvent::PointerMoved {
                    surface,
                    x: surface_x as f32,
                    y: surface_y as f32,
                }
            }
            Leave { .. } => {
                *pointer = None;
                InputEvent::PointerLeft
            }
            Button {
                button,
                serial,
                state: WEnum::Value(pressed),
                ..
            } if pointer.is_some() => {
                state.agent.serial = serial;
                InputEvent::PointerButton {
                    button: PointerButton::from_evdev(button),
                    pressed: pressed == wl_pointer::ButtonState::Pressed,
                }
            }
            event if pointer.is_some() => {
                let Some(input) = state.agent.scroll.event(event) else {
                    return;
                };
                input
            }
            _ => return,
        };
        state.changes.agent_input.push(input);
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, Agent> for State {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &Agent,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_keyboard::Event::*;
        let keys = &mut state.agent.keyboard;
        match event {
            Keymap { fd, size, .. } => keys.set_keymap(fd, size),
            Enter { surface, .. } => {
                state.agent.focus = state.surface_ids.get(&surface.id()).copied()
            }
            Leave { .. } => {
                keys.leave();
                state.agent.focus = None;
            }
            RepeatInfo { rate, delay } => keys.set_repeat(rate, delay),
            Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                keys.set_modifiers(mods_depressed, mods_latched, mods_locked, group);
                state
                    .changes
                    .agent_input
                    .push(InputEvent::Modifiers(keys.modifiers()));
            }
            Key {
                key,
                state: WEnum::Value(pressed),
                ..
            } if state.agent.focus.is_some() => keys.key(
                key,
                pressed == wl_keyboard::KeyState::Pressed,
                &mut state.changes.agent_input,
            ),
            _ => {}
        }
    }
}
