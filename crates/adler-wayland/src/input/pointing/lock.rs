use wayland_client::protocol::{wl_pointer::WlPointer, wl_surface::WlSurface};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::wp::pointer_constraints::zv1::client::{
    zwp_locked_pointer_v1::ZwpLockedPointerV1,
    zwp_pointer_constraints_v1::{Lifetime, ZwpPointerConstraintsV1},
};
use wayland_protocols::wp::relative_pointer::zv1::client::{
    zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1,
    zwp_relative_pointer_v1::{self, ZwpRelativePointerV1},
};

use crate::input::InputEvent;
use crate::state::State;

/// Keeps the pointer in place and reports how the mouse moves instead.
pub(crate) struct PointerLock {
    constraints: ZwpPointerConstraintsV1,
    movement: ZwpRelativePointerManagerV1,
    locked: Option<(ZwpLockedPointerV1, ZwpRelativePointerV1)>,
}

impl PointerLock {
    pub(crate) fn new(
        constraints: ZwpPointerConstraintsV1,
        movement: ZwpRelativePointerManagerV1,
    ) -> Self {
        Self {
            constraints,
            movement,
            locked: None,
        }
    }

    pub(crate) fn lock(
        &mut self,
        surface: &WlSurface,
        pointer: &WlPointer,
        qh: &QueueHandle<State>,
    ) {
        if self.locked.is_none() {
            self.locked = Some((
                self.constraints
                    .lock_pointer(surface, pointer, None, Lifetime::Persistent, qh, ()),
                self.movement.get_relative_pointer(pointer, qh, ()),
            ));
        }
    }

    pub(crate) fn unlock(&mut self) {
        if let Some((locked, movement)) = self.locked.take() {
            locked.destroy();
            movement.destroy();
        }
    }
}

impl Dispatch<ZwpRelativePointerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwpRelativePointerV1,
        event: zwp_relative_pointer_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_relative_pointer_v1::Event::RelativeMotion { dx, dy, .. } = event {
            state.input.push(InputEvent::PointerMovedBy {
                dx: dx as f32,
                dy: dy as f32,
            });
        }
    }
}

delegate_noop!(State: ZwpPointerConstraintsV1);
delegate_noop!(State: ZwpRelativePointerManagerV1);
delegate_noop!(State: ignore ZwpLockedPointerV1);
