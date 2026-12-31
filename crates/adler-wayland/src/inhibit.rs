use wayland_client::protocol::{wl_seat::WlSeat, wl_surface::WlSurface};
use wayland_client::{QueueHandle, delegate_noop};
use wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::client::{
    zwp_keyboard_shortcuts_inhibit_manager_v1::ZwpKeyboardShortcutsInhibitManagerV1,
    zwp_keyboard_shortcuts_inhibitor_v1::ZwpKeyboardShortcutsInhibitorV1,
};

use crate::state::State;

pub(crate) struct ShortcutInhibit {
    manager: ZwpKeyboardShortcutsInhibitManagerV1,
    inhibitor: Option<ZwpKeyboardShortcutsInhibitorV1>,
}

impl ShortcutInhibit {
    pub(crate) fn new(manager: ZwpKeyboardShortcutsInhibitManagerV1) -> Self {
        Self {
            manager,
            inhibitor: None,
        }
    }

    pub(crate) fn set(
        &mut self,
        on: bool,
        surface: &WlSurface,
        seat: &WlSeat,
        qh: &QueueHandle<State>,
    ) {
        if !on {
            if let Some(inhibitor) = self.inhibitor.take() {
                inhibitor.destroy();
            }
        } else if self.inhibitor.is_none() {
            self.inhibitor = Some(self.manager.inhibit_shortcuts(surface, seat, qh, ()));
        }
    }
}

delegate_noop!(State: ZwpKeyboardShortcutsInhibitManagerV1);
delegate_noop!(State: ignore ZwpKeyboardShortcutsInhibitorV1);
