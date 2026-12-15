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
        pane.sheet = Some(manager.get_sheet(&pane.surface, handle, top, &qh, id));
        self.state.panes.insert(id, PaneState::new((0, 0)));
        self.state.surface_ids.insert(pane.object(), id);
        self.panes.insert(id, pane);
        Some(id)
    }
}
