use std::collections::HashMap;

use kestrel_protocols::shortcuts::client::{
    kestrel_shortcut_manager_v1::{Flags, KestrelShortcutManagerV1},
    kestrel_shortcut_v1::{self, KestrelShortcutV1},
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};

use crate::state::State;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShortcutOptions {
    pub unmaskable: bool,
    pub lock_screen: bool,
}

impl ShortcutOptions {
    fn flags(self) -> Flags {
        let mut flags = Flags::empty();
        flags.set(Flags::Unmaskable, self.unmaskable);
        flags.set(Flags::LockScreen, self.lock_screen);
        flags
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutPhase {
    Pressed,
    Released,
    Cancelled,
}

pub(crate) struct Shortcuts {
    manager: KestrelShortcutManagerV1,
    bound: HashMap<u32, KestrelShortcutV1>,
}

impl Shortcuts {
    pub(crate) fn new(manager: KestrelShortcutManagerV1) -> Self {
        Self {
            manager,
            bound: HashMap::new(),
        }
    }

    pub(crate) fn bind(
        &mut self,
        id: u32,
        accelerator: &str,
        options: ShortcutOptions,
        qh: &QueueHandle<State>,
    ) {
        let shortcut = self
            .manager
            .bind(accelerator.into(), options.flags(), qh, id);
        if let Some(replaced) = self.bound.insert(id, shortcut) {
            replaced.destroy();
        }
    }

    pub(crate) fn unbind(&mut self, id: u32) {
        if let Some(shortcut) = self.bound.remove(&id) {
            shortcut.destroy();
        }
    }
}

impl Dispatch<KestrelShortcutV1, u32> for State {
    fn event(
        state: &mut Self,
        _: &KestrelShortcutV1,
        event: kestrel_shortcut_v1::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let phase = match event {
            kestrel_shortcut_v1::Event::Pressed { serial, .. } => {
                state.last_serial = serial;
                ShortcutPhase::Pressed
            }
            kestrel_shortcut_v1::Event::Released { .. } => ShortcutPhase::Released,
            kestrel_shortcut_v1::Event::Cancelled => ShortcutPhase::Cancelled,
            _ => return,
        };
        state.changes.shortcuts.push((*id, phase));
    }
}

delegate_noop!(State: KestrelShortcutManagerV1);
