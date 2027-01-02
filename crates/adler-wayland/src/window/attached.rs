use super::Window;
use crate::Error;
use crate::state::PaneState;
use crate::surface::glass::GlassRole;
use crate::surface::pane::{Pane, SurfaceId};
use crate::surface::role::popup::{PopupObjects, PopupPosition, positioner};
use kestrel_protocols::decoration::client::kestrel_decoration_v1::KestrelDecorationV1;
use wayland_client::protocol::wl_surface::WlSurface;

impl Window {
    pub fn open_popup(
        &mut self,
        parent: SurfaceId,
        position: PopupPosition,
        grab: bool,
        parent_press: bool,
    ) -> Result<SurfaceId, Error> {
        let wm_base = self
            .globals
            .wm_base
            .as_ref()
            .ok_or("the compositor has no xdg-shell")?;
        let qh = self.queue.handle();
        let id = SurfaceId(self.next_id);
        self.next_id += 1;
        let mut pane = Pane::new(&self.globals, id, GlassRole::Transient, &qh);
        let xdg_surface = wm_base.get_xdg_surface(&pane.surface, &qh, id);
        let mut state = PaneState::new(position.size);
        state.popup_margin = position.margin;
        state.parent_margin = self
            .state
            .panes
            .get(&parent)
            .map_or(0, |parent| parent.popup_margin);
        let placed = positioner(wm_base, position.relative_to(state.parent_margin), &qh);
        let parent_surface = match parent {
            SurfaceId::MAIN => self.role.xdg_surface(),
            other => self.panes[&other]
                .popup
                .as_ref()
                .map(|popup| &popup.xdg_surface),
        };
        let popup = xdg_surface.get_popup(parent_surface, &placed, &qh, id);
        placed.destroy();
        match self.decoration(parent) {
            Some((decoration, _)) => decoration.get_popup(&popup),
            None => {
                let pane = &self.panes[&parent];
                let layer = pane.layer.as_ref().map(|layer| &layer.surface);
                if let Some(layer) = layer.or_else(|| pane.role.as_ref()?.layer()) {
                    layer.get_popup(&popup);
                }
            }
        }
        if grab {
            popup.grab(&self.globals.seat, self.state.last_serial);
            if parent_press && let Some(manager) = &self.globals.window_manager {
                manager.handle_parent_press(&popup);
            }
        }
        pane.surface.commit();
        pane.popup = Some(PopupObjects::new(xdg_surface, popup));
        self.state.panes.insert(id, state);
        self.state.surface_ids.insert(pane.object(), id);
        self.panes.insert(id, pane);
        Ok(id)
    }

    pub fn open_decoration(&mut self, toplevel: u32) -> Option<SurfaceId> {
        let qh = self.queue.handle();
        let toplevels = self.state.toplevels.as_ref()?;
        let manager = toplevels.decorations.as_ref()?;
        let handle = toplevels.handle(toplevel)?;
        let id = SurfaceId(self.next_id);
        self.next_id += 1;
        let mut pane = Pane::new(&self.globals, id, GlassRole::Window, &qh);
        pane.decoration = Some((
            manager.get_decoration(&pane.surface, handle, &qh, id),
            toplevel,
        ));
        self.state.panes.insert(id, PaneState::new((0, 0)));
        self.state.surface_ids.insert(pane.object(), id);
        self.panes.insert(id, pane);
        Some(id)
    }

    pub fn move_by_decoration(&self, id: SurfaceId) {
        if let Some((decoration, _)) = self.decoration(id) {
            decoration._move(&self.globals.seat, self.state.last_serial);
        }
    }

    pub fn toggle_maximized_by_decoration(&self, id: SurfaceId) {
        if let Some((decoration, _)) = self.decoration(id) {
            decoration.toggle_maximized();
        }
    }

    fn decoration(&self, id: SurfaceId) -> Option<&(KestrelDecorationV1, u32)> {
        self.panes.get(&id)?.decoration.as_ref()
    }

    /// Gives the popup's grab up while it closes, or takes it back.
    pub fn yield_popup(&self, id: SurfaceId, yielding: bool) {
        if let (Some(manager), Some(popup)) = (
            &self.globals.window_manager,
            self.panes.get(&id).and_then(|pane| pane.popup.as_ref()),
        ) {
            manager.yield_grab(&popup.popup, u32::from(yielding));
        }
    }

    pub fn set_popup_input(&self, id: SurfaceId, area: [i32; 4]) {
        self.set_input(&self.panes[&id].surface, area);
    }

    pub(super) fn set_input(&self, surface: &WlSurface, [x, y, width, height]: [i32; 4]) {
        let region = self
            .globals
            .compositor
            .create_region(&self.queue.handle(), ());
        if width > 0 && height > 0 {
            region.add(x, y, width, height);
        }
        surface.set_input_region(Some(&region));
        region.destroy();
    }

    pub fn move_popup(&mut self, id: SurfaceId, position: PopupPosition) {
        let qh = self.queue.handle();
        if let (Some(wm_base), Some(popup)) = (
            &self.globals.wm_base,
            self.panes.get_mut(&id).and_then(|pane| pane.popup.as_mut()),
        ) {
            popup.reposition(
                wm_base,
                position.relative_to(self.state.panes[&id].parent_margin),
                &qh,
            );
        }
    }

    pub fn open_sheet(&mut self, toplevel: u32, top: u32) -> Option<SurfaceId> {
        let qh = self.queue.handle();
        let toplevels = self.state.toplevels.as_ref()?;
        let manager = toplevels.sheets.as_ref()?;
        let handle = toplevels.handle(toplevel)?;
        let id = SurfaceId(self.next_id);
        self.next_id += 1;
        let mut pane = Pane::new(&self.globals, id, GlassRole::Window, &qh);
        pane.sheet = Some((manager.get_sheet(&pane.surface, handle, top, &qh, id), top));
        self.state.panes.insert(id, PaneState::new((0, 0)));
        self.state.surface_ids.insert(pane.object(), id);
        self.panes.insert(id, pane);
        Some(id)
    }

    pub fn move_sheet(&mut self, id: SurfaceId, top: u32) {
        let Some((sheet, known)) = self.panes.get_mut(&id).and_then(|pane| pane.sheet.as_mut())
        else {
            return;
        };
        if *known != top {
            sheet.set_top(top);
            *known = top;
        }
    }

    pub fn focus_surface(&mut self, id: SurfaceId) {
        let Some(token) = self.activation_token(None) else {
            return;
        };
        if let (Some(activation), Some(pane)) = (&self.activation, self.panes.get(&id)) {
            activation.activate(token, &pane.surface);
        }
    }
}
