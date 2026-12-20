use kestrel_protocols::toplevel_control::client::kestrel_toplevel_control_v1::Direction;
use kestrel_protocols::workspaces::client::kestrel_workspace_manager_v1::{
    self, KestrelWorkspaceManagerV1,
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};

use crate::state::State;
use crate::toplevels::Toplevels;

pub(crate) struct Workspaces {
    pub(crate) manager: KestrelWorkspaceManagerV1,
    pub(crate) count: u32,
    pub(crate) active: u32,
}

impl Workspaces {
    pub(crate) fn new(manager: KestrelWorkspaceManagerV1) -> Self {
        Self {
            manager,
            count: 1,
            active: 0,
        }
    }

    pub(crate) fn activate(&self, index: u32) {
        self.manager.activate(index);
    }

    pub(crate) fn step(&self, steps: i32) {
        self.manager.step(steps);
    }

    pub(crate) fn slide(&self, position: f32) {
        if self.manager.version() >= 2 {
            self.manager.slide(f64::from(position));
        }
    }

    pub(crate) fn settle(&self, index: u32, velocity: f32) {
        if self.manager.version() >= 2 {
            self.manager.settle(index, f64::from(velocity));
        } else {
            self.manager.activate(index);
        }
    }
}

impl Toplevels {
    pub(crate) fn arrange(&self, id: u32, mode: u32, [x, y, w, h]: [i32; 4]) {
        use kestrel_protocols::toplevel_control::client::kestrel_toplevel_control_v1::Arrangement;
        if let Some(control) = self.control(id)
            && control.version() >= 10
            && let Ok(mode) = Arrangement::try_from(mode)
        {
            control.arrange(mode, x, y, w, h);
        }
    }

    pub(crate) fn move_to_workspace(&self, id: u32, index: u32) {
        if let Some(control) = self.control(id) {
            control.move_to_workspace(index);
        }
    }

    pub(crate) fn set_sticky(&self, id: u32, on: bool) {
        if let Some(control) = self.control(id) {
            control.set_sticky(u32::from(on));
        }
    }

    pub(crate) fn move_to_display(&self, id: u32, direction: u32) {
        if let Some(control) = self.control(id) {
            control.move_to_display(Direction::from_bits_truncate(direction));
        }
    }
}

impl Dispatch<KestrelWorkspaceManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &KestrelWorkspaceManagerV1,
        event: kestrel_workspace_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(workspaces) = &mut state.workspaces else {
            return;
        };
        match event {
            kestrel_workspace_manager_v1::Event::Workspaces { count, active } => {
                workspaces.count = count;
                workspaces.active = active;
                state.changes.workspaces = true;
            }
            kestrel_workspace_manager_v1::Event::EditNote { id, x, y } => {
                state.changes.board_note = Some((id, x, y));
            }
            kestrel_workspace_manager_v1::Event::Pointed { active, count } => {
                state.changes.pointed = Some((active, count));
            }
            _ => {}
        }
    }
}
