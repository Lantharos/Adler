use crate::input::Asker;
use crate::input::transfer::give::{Giving, Goods, ReadText};
use crate::surface::picture::PointerPicture;

use super::Window;
use crate::input::transfer::selection::Selection;

impl Window {
    pub fn give_files(&mut self, agent: bool, uris: &[String], icon: Option<PointerPicture<'_>>) {
        self.give(agent, Goods::files(uris), icon);
    }

    /// Lets someone drag text to wherever they want it, which is read where they drop it.
    pub fn give_text(&mut self, agent: bool, read: ReadText) {
        self.give(agent, Goods::Text(read), None);
    }

    fn give(&mut self, agent: bool, goods: Goods, icon: Option<PointerPicture<'_>>) {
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
        let given = giving.start(goods, icon, &self.queue.handle());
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

    /// Asks for what was copied last, which comes as [`InputEvent::Pasted`]. Says whether there is any.
    ///
    /// [`InputEvent::Pasted`]: crate::InputEvent::Pasted
    pub fn paste(&mut self, asker: Asker, files: bool) -> bool {
        self.state
            .drops
            .as_mut()
            .is_some_and(|drops| drops.paste(asker, files))
    }

    /// Like [`paste`](Self::paste), for the text that was selected last, wherever that was.
    pub fn paste_selected(&mut self, asker: Asker) -> bool {
        let state = &mut self.state;
        match (&state.primary, &mut state.drops) {
            (Some(primary), Some(drops)) => primary.paste(asker, drops),
            _ => false,
        }
    }

    /// Says that text was selected here, for a middle click to paste.
    pub fn offer_selected(&self, read: ReadText) {
        if let Some(primary) = &self.state.primary {
            primary.offer(read, self.state.last_serial, &self.queue.handle());
        }
    }
}
