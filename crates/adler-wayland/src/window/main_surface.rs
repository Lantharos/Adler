use wayland_client::QueueHandle;

use crate::state::{PaneState, State};
use crate::surface::pane::{Pane, SurfaceId};
use crate::surface::role::RoleObjects;
use crate::surface::role::toplevel::Toplevel;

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
        if let Some(toplevel) = self.role.toplevel() {
            toplevel._move(&self.globals.seat, self.state.last_serial);
        }
    }

    pub fn minimize_window(&self) {
        if let Some(toplevel) = self.role.toplevel() {
            toplevel.set_minimized();
        }
    }

    pub fn toggle_maximize_window(&self) {
        if let Some(toplevel) = self.role.toplevel() {
            if self.state.maximized {
                toplevel.unset_maximized();
            } else {
                toplevel.set_maximized();
            }
        }
    }

    /// Whether this is an ordinary window, and no part of a shell.
    pub fn can_hide(&self) -> bool {
        !self.role.shell()
    }

    /// Takes the window off the screen, while the program keeps running.
    pub fn hide_window(&mut self) {
        let RoleObjects::Toplevel { objects, .. } = &mut self.role else {
            return;
        };
        let Some(toplevel) = objects.take() else {
            return;
        };
        toplevel.destroy();
        let surface = &self.panes[&SurfaceId::MAIN].surface;
        surface.attach(None, 0, 0);
        surface.commit();
        self.buffers.clear();
        let shown = &self.state.panes[&SurfaceId::MAIN];
        let size = match self.state.maximized {
            true => self.opening_size,
            false => shown.size,
        };
        let hidden = PaneState {
            scale: shown.scale,
            ..PaneState::new(size)
        };
        self.state.panes.insert(SurfaceId::MAIN, hidden);
        self.state.portal_parent = None;
        self.state.suspended = false;
    }

    /// Opens the window again after [`hide_window`](Self::hide_window).
    pub fn show_window(&mut self) {
        let RoleObjects::Toplevel { role, objects } = &mut self.role else {
            return;
        };
        if objects.is_some() {
            return;
        }
        let surface = &self.panes[&SurfaceId::MAIN].surface;
        let wm_base = self.globals.wm_base.as_ref().expect("the window was open");
        let qh = self.queue.handle();
        let window = Toplevel::new(role, surface, wm_base, &self.available, &qh);
        if self.state.maximized {
            window.toplevel.set_maximized();
        }
        *objects = Some(window);
        surface.commit();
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
