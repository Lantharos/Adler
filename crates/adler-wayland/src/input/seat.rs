use wayland_client::protocol::{wl_keyboard, wl_pointer, wl_seat, wl_touch};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1,
};

use crate::input::{CursorShape, InputEvent, PointerButton, compose};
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
        if capabilities.contains(wl_seat::Capability::Pointer) {
            if state.pointer.is_none() {
                let pointer = seat.get_pointer(qh, ());
                state.cursor_device = Some(state.cursor_shapes.get_pointer(&pointer, qh, ()));
                state.pointer = Some(pointer);
            }
        } else {
            if let Some(device) = state.cursor_device.take() {
                device.destroy();
            }
            if let Some(pointer) = state.pointer.take()
                && pointer.version() >= 3
            {
                pointer.release();
            }
            state.enter_serial = None;
        }
        if capabilities.contains(wl_seat::Capability::Touch) {
            if state.touch.is_none() {
                state.touch = Some(seat.get_touch(qh, ()));
            }
        } else if let Some(touch) = state.touch.take() {
            if touch.version() >= 3 {
                touch.release();
            }
            state.touch_point = None;
        }
        if capabilities.contains(wl_seat::Capability::Keyboard) {
            if state.keyboard_proxy.is_none() {
                state.keyboard_proxy = Some(seat.get_keyboard(qh, ()));
            }
        } else if let Some(keyboard) = state.keyboard_proxy.take() {
            if keyboard.version() >= 3 {
                keyboard.release();
            }
            state.keyboard.leave();
            state.keyboard_surface = None;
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
                if state.touch_point.replace(id).is_some() {
                    state.input.push(InputEvent::PointerButton {
                        button: PointerButton::Primary,
                        pressed: false,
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
                    x: x as f32,
                    y: y as f32,
                });
                state.input.push(InputEvent::PointerButton {
                    button: PointerButton::Primary,
                    pressed: true,
                });
            }
            wl_touch::Event::Motion { id, x, y, .. } if state.touch_point == Some(id) => {
                state.input.push(InputEvent::PointerMoved {
                    surface: state.pointer_surface,
                    x: x as f32,
                    y: y as f32,
                });
            }
            wl_touch::Event::Up { id, .. } if state.touch_point == Some(id) => {
                state.touch_point = None;
                state.input.push(InputEvent::PointerButton {
                    button: PointerButton::Primary,
                    pressed: false,
                });
                state.input.push(InputEvent::PointerLeft);
            }
            wl_touch::Event::Cancel if state.touch_point.take().is_some() => {
                state.input.push(InputEvent::PointerLeft);
                state.input.push(InputEvent::PointerButton {
                    button: PointerButton::Primary,
                    pressed: false,
                });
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
                let modifiers = state.keyboard.modifiers();
                state.input.push(InputEvent::Modifiers(modifiers));
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                state.keyboard.set_repeat(rate, delay)
            }
            wl_keyboard::Event::Enter { surface, .. } => {
                state.keyboard_surface = state.surface_ids.get(&surface.id()).copied();
                compose::prepare();
            }
            wl_keyboard::Event::Leave { .. } => {
                state.changes.blurred = state.keyboard_surface.take();
                state.keyboard.leave();
            }
            _ => {}
        }
    }
}

impl State {
    pub(crate) fn apply_cursor(&self) {
        if let Some((device, serial)) = self
            .tablets
            .as_ref()
            .and_then(|tablets| tablets.near.as_ref())
            && self.cursor != CursorShape::Hidden
        {
            device.set_shape(*serial, wayland_shape(self.cursor));
        }
        let Some(serial) = self.enter_serial else {
            return;
        };
        match (self.cursor, &self.pointer, &self.cursor_device) {
            (CursorShape::Hidden, Some(pointer), _) => pointer.set_cursor(serial, None, 0, 0),
            (shape, _, Some(device)) => device.set_shape(serial, wayland_shape(shape)),
            _ => {}
        }
    }
}

fn wayland_shape(cursor: CursorShape) -> wp_cursor_shape_device_v1::Shape {
    use wp_cursor_shape_device_v1::Shape;
    match cursor {
        CursorShape::Default => Shape::Default,
        CursorShape::Text => Shape::Text,
        CursorShape::Grab => Shape::Grab,
        CursorShape::Grabbing => Shape::Grabbing,
        CursorShape::ColumnResize => Shape::ColResize,
        CursorShape::RowResize => Shape::RowResize,
        CursorShape::Crosshair => Shape::Crosshair,
        CursorShape::Hidden => Shape::Default,
        CursorShape::Move => Shape::Move,
        CursorShape::NorthResize => Shape::NResize,
        CursorShape::SouthResize => Shape::SResize,
        CursorShape::EastResize => Shape::EResize,
        CursorShape::WestResize => Shape::WResize,
        CursorShape::NorthEastResize => Shape::NeResize,
        CursorShape::NorthWestResize => Shape::NwResize,
        CursorShape::SouthEastResize => Shape::SeResize,
        CursorShape::SouthWestResize => Shape::SwResize,
    }
}

delegate_noop!(State: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1);
delegate_noop!(State: wp_cursor_shape_device_v1::WpCursorShapeDeviceV1);
