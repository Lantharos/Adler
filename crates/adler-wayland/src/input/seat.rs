use wayland_client::protocol::{wl_keyboard, wl_pointer, wl_seat};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1,
};

use crate::input::{CursorShape, InputEvent, PointerButton};
use crate::state::State;
use crate::surface::pane::SurfaceId;

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
        else {
            return;
        };
        if capabilities.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
            let pointer = seat.get_pointer(qh, ());
            state.cursor_device = Some(state.cursor_shapes.get_pointer(&pointer, qh, ()));
            state.pointer = Some(pointer);
        }
        if capabilities.contains(wl_seat::Capability::Keyboard) && state.keyboard_proxy.is_none() {
            state.keyboard_proxy = Some(seat.get_keyboard(qh, ()));
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            } => {
                state.pointer_surface = state
                    .surface_ids
                    .get(&surface.id())
                    .copied()
                    .unwrap_or(SurfaceId::MAIN);
                state.enter_serial = Some(serial);
                state.apply_cursor();
                state.input.push(InputEvent::PointerMoved {
                    surface: state.pointer_surface,
                    x: surface_x as f32,
                    y: surface_y as f32,
                });
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                state.input.push(InputEvent::PointerMoved {
                    surface: state.pointer_surface,
                    x: surface_x as f32,
                    y: surface_y as f32,
                });
            }
            wl_pointer::Event::Leave { .. } => {
                state.enter_serial = None;
                state.input.push(InputEvent::PointerLeft);
            }
            wl_pointer::Event::Button {
                serial,
                button,
                state: WEnum::Value(pressed),
                ..
            } => {
                state.last_serial = serial;
                state.input.push(InputEvent::PointerButton {
                    button: PointerButton::from_evdev(button),
                    pressed: pressed == wl_pointer::ButtonState::Pressed,
                });
            }
            wl_pointer::Event::Axis {
                axis: WEnum::Value(axis),
                value,
                ..
            } => {
                let (dx, dy) = match axis {
                    wl_pointer::Axis::HorizontalScroll => (value as f32, 0.0),
                    _ => (0.0, value as f32),
                };
                state.input.push(InputEvent::Scroll { dx, dy });
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap { fd, size, .. } => state.keyboard.set_keymap(fd, size),
            wl_keyboard::Event::Key {
                serial,
                key,
                state: WEnum::Value(pressed),
                ..
            } => {
                state.last_serial = serial;
                let pressed = pressed == wl_keyboard::KeyState::Pressed;
                state.keyboard.key(key, pressed, &mut state.input);
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                state
                    .keyboard
                    .set_modifiers(mods_depressed, mods_latched, mods_locked, group);
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                state.keyboard.set_repeat(rate, delay)
            }
            wl_keyboard::Event::Leave { .. } => state.keyboard.stop_repeat(),
            _ => {}
        }
    }
}

impl State {
    pub(crate) fn apply_cursor(&self) {
        if let (Some(device), Some(serial)) = (&self.cursor_device, self.enter_serial) {
            device.set_shape(serial, shape(self.cursor));
        }
    }
}

fn shape(cursor: CursorShape) -> wp_cursor_shape_device_v1::Shape {
    use wp_cursor_shape_device_v1::Shape;
    match cursor {
        CursorShape::Default => Shape::Default,
        CursorShape::Text => Shape::Text,
        CursorShape::Grab => Shape::Grab,
        CursorShape::Grabbing => Shape::Grabbing,
        CursorShape::ColumnResize => Shape::ColResize,
        CursorShape::RowResize => Shape::RowResize,
    }
}

delegate_noop!(State: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1);
delegate_noop!(State: wp_cursor_shape_device_v1::WpCursorShapeDeviceV1);
