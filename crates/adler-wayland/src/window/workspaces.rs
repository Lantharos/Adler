use crate::motion::Motion;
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

    pub fn slide_workspaces(&self, position: f32) {
        if let Some(workspaces) = &self.state.workspaces {
            workspaces.slide(position);
        }
    }

    pub fn settle_workspaces(&self, index: u32, velocity: f32) {
        if let Some(workspaces) = &self.state.workspaces {
            workspaces.settle(index, velocity);
        }
    }

    pub fn hold_swipe(&mut self, id: u32, fingers: u32, vertical: bool) {
        let qh = self.queue.handle();
        if let Some(swipes) = &mut self.state.swipes {
            swipes.hold(id, fingers, vertical, &qh);
        }
    }

    pub fn release_swipe(&mut self, id: u32) {
        if let Some(swipes) = &mut self.state.swipes {
            swipes.release(id);
        }
    }

    pub fn motion(&self) -> Motion {
        self.state.motion
    }

    /// Whether the compositor says how much things should move.
    pub fn has_motion(&self) -> bool {
        self.state.has_motion
    }

    pub fn arrange_toplevel(&self, id: u32, mode: u32, area: [i32; 4]) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.arrange(id, mode, area);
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
