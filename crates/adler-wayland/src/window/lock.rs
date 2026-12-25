use crate::Error;
use crate::output::OutputInfo;
use crate::sources::{InputSources, ListedSources};
use crate::state::{PaneState, SessionLock};
use crate::surface::glass::GlassRole;
use crate::surface::pane::{Pane, SurfaceId};
use crate::surface::ready::announce_lifting;

use super::Window;

impl Window {
    pub fn outputs(&self) -> Vec<OutputInfo> {
        self.state.outputs.listed()
    }

    pub fn open_cover(&mut self, output: u32) -> Option<SurfaceId> {
        if self.state.lock_output == Some(output) {
            return None;
        }
        let output = self.state.outputs.find(output)?;
        let qh = self.queue.handle();
        let id = SurfaceId(self.next_id);
        let mut pane = Pane::new(&self.globals, id, GlassRole::Transient, &qh);
        pane.role = self.role.take(&pane.surface, &output.object, id, &qh);
        if pane.role.is_none() {
            pane.destroy();
            return None;
        }
        if pane.is_role_layer() {
            pane.commit();
        }
        self.next_id += 1;
        self.state.panes.insert(id, PaneState::new((0, 0)));
        self.state.surface_ids.insert(pane.object(), id);
        self.panes.insert(id, pane);
        Some(id)
    }

    pub fn input_sources(&self) -> Option<ListedSources<'_>> {
        self.state.input_sources.as_ref().map(InputSources::listed)
    }

    pub fn activate_input_source(&self, index: usize) {
        if let Some(sources) = &self.state.input_sources {
            sources.activate(index);
        }
    }

    pub fn activate_input_property(&self, key: &str, checked: bool) {
        if let Some(sources) = &self.state.input_sources {
            sources.activate_property(key, checked);
        }
    }

    pub fn show_over_lock(&self, id: SurfaceId) {
        if let Some(manager) = &self.reveal
            && let Some(pane) = self.panes.get(&id)
        {
            manager.show_over_lock(&pane.surface);
        }
    }

    pub fn reveal_session(&self) {
        if let Some(reveal) = &self.reveal {
            reveal.reveal();
        }
        announce_lifting();
    }

    pub fn finish(&mut self) -> Result<(), Error> {
        let Some(lock) = self.role.lock() else {
            return Ok(());
        };
        while self.state.session_lock == SessionLock::Pending {
            self.queue.blocking_dispatch(&mut self.state)?;
        }
        if self.state.session_lock == SessionLock::Refused {
            return Err("something else keeps the session locked".into());
        }
        lock.unlock_and_destroy();
        self.connection.roundtrip()?;
        Ok(())
    }
}
