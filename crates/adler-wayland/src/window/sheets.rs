use super::Window;
use crate::state::PaneState;
use crate::surface::glass::GlassRole;
use crate::surface::pane::{Pane, SurfaceId};

impl Window {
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
