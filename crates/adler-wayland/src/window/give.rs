use crate::input::give::{DragIcon, Giving};

use super::Window;

impl Window {
    pub fn give_files(&mut self, uris: &[String], icon: Option<DragIcon<'_>>) {
        let (Some(drops), Some(shm)) = (&self.state.drops, &self.shm) else {
            return;
        };
        let Some(origin) = self.panes.get(&self.state.pointer_surface) else {
            return;
        };
        let giving = Giving {
            globals: &self.globals,
            manager: &drops.manager,
            device: &drops.device,
            shm,
            origin: &origin.surface,
            serial: self.state.last_serial,
        };
        let given = giving.start(uris, icon, &self.queue.handle());
        self.state.given = Some(given);
    }

    pub fn copy(&mut self, mime: &str, bytes: Vec<u8>) {
        let queue = self.queue.handle();
        if let Some(clipboard) = self.state.clipboard.as_mut() {
            clipboard.copy(mime, bytes, &queue);
        }
    }
}
