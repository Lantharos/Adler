use crate::input_mode::InputMode;
use crate::toplevels::Peek;
use crate::window::Window;

impl Window {
    pub fn input_mode(&self) -> InputMode {
        self.state.input_mode
    }

    pub fn peek(&self, mode: Peek) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.peek(mode);
        }
    }

    pub fn watch_overlap(&mut self, id: u32, output: u32, area: [i32; 4]) {
        let qh = self.queue.handle();
        let (Some(overlaps), Some(output)) =
            (&mut self.state.overlaps, self.state.outputs.find(output))
        else {
            return;
        };
        overlaps.watch(id, &output.object, area, &qh);
    }

    pub fn unwatch_overlap(&mut self, id: u32) {
        if let Some(overlaps) = &mut self.state.overlaps {
            overlaps.unwatch(id);
        }
    }
}
