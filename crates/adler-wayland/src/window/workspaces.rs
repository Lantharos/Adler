use crate::window::Window;

impl Window {
    pub fn workspaces(&self) -> Option<(u32, u32)> {
        self.state
            .workspaces
            .as_ref()
            .map(|workspaces| (workspaces.count, workspaces.active))
    }

    pub fn activate_workspace(&self, index: u32) {
        if let Some(workspaces) = &self.state.workspaces {
            workspaces.activate(index);
        }
    }

    pub fn step_workspace(&self, steps: i32) {
        if let Some(workspaces) = &self.state.workspaces {
            workspaces.step(steps);
        }
    }

    pub fn move_toplevel_to_workspace(&self, id: u32, index: u32) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.move_to_workspace(id, index);
        }
    }

    pub fn set_sticky(&self, id: u32, on: bool) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.set_sticky(id, on);
        }
    }

    pub fn move_toplevel_to_display(&self, id: u32, direction: u32) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.move_to_display(id, direction);
        }
    }
}
