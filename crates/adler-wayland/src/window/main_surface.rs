use wayland_client::QueueHandle;

use crate::state::{PaneState, State};
use crate::surface::pane::{Pane, SurfaceId};
use crate::surface::role::RoleObjects;

use super::Window;

pub(super) fn place(
    pane: &mut Pane,
    role: &RoleObjects,
    state: &mut State,
    shown: bool,
    qh: &QueueHandle<State>,
) -> bool {
    let Some(output) = state.outputs.main() else {
        return false;
    };
    pane.role = role.take(&pane.surface, &output.object, SurfaceId::MAIN, qh);
    if role.lock().is_some() {
        state.lock_output = Some(output.name);
    } else if shown {
        pane.commit();
    }
    true
}

impl Window {
    pub fn portal_parent(&self) -> Option<&str> {
        self.state.portal_parent.as_deref()
    }

    pub fn move_window(&self) {
        if let RoleObjects::Toplevel { toplevel, .. } = &self.role {
            toplevel._move(&self.globals.seat, self.state.last_serial);
        }
    }

    pub fn minimize_window(&self) {
        if let RoleObjects::Toplevel { toplevel, .. } = &self.role {
            toplevel.set_minimized();
        }
    }

    pub fn toggle_maximize_window(&self) {
        if let RoleObjects::Toplevel { toplevel, .. } = &self.role {
            if self.state.maximized {
                toplevel.unset_maximized();
            } else {
                toplevel.set_maximized();
            }
        }
    }

    pub fn main_lost(&self) -> bool {
        self.state.main_lost && self.state.outputs.main().is_some()
    }

    pub fn main_output(&self) -> Option<u32> {
        self.state.outputs.main().map(|output| output.name)
    }

    pub fn reopen_main(&mut self, shown: bool) {
        self.close_surface(SurfaceId::MAIN);
        let qh = self.queue.handle();
        let mut pane = Pane::new(&self.globals, SurfaceId::MAIN, self.role.glass(), &qh);
        place(&mut pane, &self.role, &mut self.state, shown, &qh);
        self.state.main_lost = false;
        self.state
            .panes
            .insert(SurfaceId::MAIN, PaneState::new((0, 0)));
        self.state
            .surface_ids
            .insert(pane.object(), SurfaceId::MAIN);
        self.panes.insert(SurfaceId::MAIN, pane);
    }
}
