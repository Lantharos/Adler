use wayland_client::protocol::{wl_keyboard, wl_pointer, wl_seat};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1,
};

use crate::input::{CursorShape, InputEvent, PointerButton, compose};
use crate::state::State;
use crate::surface::pane::SurfaceId;
use crate::surface::picture::PictureSurface;

/// A pointer of the app's own, which takes the place of any shape. Without a picture there is none.
pub(crate) struct OwnCursor {
    pub(crate) picture: Option<PictureSurface>,
    pub(crate) hotspot: (i32, i32),
}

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
            state
                .touch
                .proxy
                .get_or_insert_with(|| seat.get_touch(qh, ()));
        } else {
            state.touch.remove();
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
            state.changes.focus = true;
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
                state.mouse_surface = state
                    .surface_ids
                    .get(&surface.id())
                    .copied()
                    .unwrap_or(SurfaceId::MAIN);
                state.enter_serial = Some(serial);
                state.apply_cursor();
                state.mouse_moved(surface_x as f32, surface_y as f32);
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => state.mouse_moved(surface_x as f32, surface_y as f32),
            wl_pointer::Event::Leave { .. } => {
                state.enter_serial = None;
                if !state.touch.down() {
                    state.input.push(InputEvent::PointerLeft);
                }
            }
            wl_pointer::Event::Button {
                serial,
                button,
                state: WEnum::Value(pressed),
                ..
            } if !state.touch.down() => {
                state.last_serial = serial;
                state.input.push(InputEvent::PointerButton {
                    button: PointerButton::from_evdev(button),
                    pressed: pressed == wl_pointer::ButtonState::Pressed,
                });
            }
            event => {
                if let Some(input) = state.scroll.event(event) {
                    state.input.push(input);
                }
            }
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
                state.changes.focus = true;
                compose::prepare();
            }
            wl_keyboard::Event::Leave { .. } => {
                state.changes.blurred = state.keyboard_surface.take();
                state.changes.focus = true;
                state.keyboard.leave();
            }
            _ => {}
        }
    }
}

impl State {
    fn mouse_moved(&mut self, x: f32, y: f32) {
        if self.touch.down() {
            return;
        }
        self.pointer_surface = self.mouse_surface;
        self.input.push(InputEvent::PointerMoved {
            surface: self.pointer_surface,
            x,
            y,
        });
    }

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
        if let (Some(own), Some(pointer)) = (&self.own_cursor, &self.pointer) {
            let surface = own.picture.as_ref().map(|picture| &picture.surface);
            pointer.set_cursor(serial, surface, own.hotspot.0, own.hotspot.1);
            return;
        }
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
        CursorShape::Pointer => Shape::Pointer,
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
