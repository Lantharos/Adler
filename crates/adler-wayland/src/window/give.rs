use crate::input::transfer::give::Giving;
use crate::surface::picture::PointerPicture;

use super::Window;
use crate::input::transfer::selection::Selection;

impl Window {
    pub fn give_files(&mut self, agent: bool, uris: &[String], icon: Option<PointerPicture<'_>>) {
        let (drops, origin, serial, pending) = if agent {
            (
                &self.state.agent.drops,
                self.state.agent.pointer,
                self.state.agent.serial,
                &mut self.state.agent.given,
            )
        } else {
            (
                &self.state.drops,
                Some(self.state.pointer_surface),
                self.state.last_serial,
                &mut self.state.given,
            )
        };
        let (Some(drops), Some(shm)) = (drops, &self.shm) else {
            return;
        };
        let Some(origin) = origin.and_then(|id| self.panes.get(&id)) else {
            return;
        };
        let giving = Giving {
            globals: &self.globals,
            manager: &drops.manager,
            device: &drops.device,
            shm,
            origin: &origin.surface,
            serial,
        };
        let given = giving.start(uris, icon, &self.queue.handle());
        *pending = Some(given);
    }

    pub fn copy(&mut self, mime: &str, bytes: Vec<u8>) {
        let queue = self.queue.handle();
        if let Some(clipboard) = self.state.clipboard.as_mut() {
            clipboard.copy(mime, bytes, &queue);
        } else if let Some(drops) = &self.state.drops {
            Selection::bytes(mime, bytes).offer(drops, self.state.last_serial, &queue);
        }
    }

    pub fn copy_files(&mut self, uris: &[String], cut: bool) {
        if !uris.is_empty()
            && let Some(drops) = &self.state.drops
        {
            Selection::files(uris, cut).offer(drops, self.state.last_serial, &self.queue.handle());
        }
    }

    pub fn paste(&mut self, id: u32, files: bool) -> bool {
        self.state
            .drops
            .as_mut()
            .is_some_and(|drops| drops.paste(id, files))
    }
}
