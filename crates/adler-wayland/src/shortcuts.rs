use std::collections::HashMap;

use kestrel_protocols::shortcuts::client::{
    kestrel_shortcut_manager_v1::{self, Flags, KestrelShortcutManagerV1},
    kestrel_shortcut_v1::{self, KestrelShortcutV1},
};
use wayland_client::{Connection, Dispatch, QueueHandle};

use crate::state::State;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShortcutOptions {
    pub unmaskable: bool,
    pub lock_screen: bool,
    pub repeats: bool,
}

impl ShortcutOptions {
    fn flags(self) -> Flags {
        let mut flags = Flags::empty();
        flags.set(Flags::Unmaskable, self.unmaskable);
        flags.set(Flags::LockScreen, self.lock_screen);
        flags.set(Flags::Repeats, self.repeats);
        flags
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutPhase {
    Pressed,
    Released,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutEvent {
    pub id: u32,
    pub phase: ShortcutPhase,
    pub serial: u32,
    pub output: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LockKeys {
    pub caps_lock: bool,
    pub num_lock: bool,
}

pub(crate) struct Shortcuts {
    manager: KestrelShortcutManagerV1,
    bound: HashMap<u32, KestrelShortcutV1>,
    output: Option<String>,
}

impl Shortcuts {
    pub(crate) fn new(manager: KestrelShortcutManagerV1) -> Self {
        Self {
            manager,
            bound: HashMap::new(),
            output: None,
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

    pub(crate) fn consume_held(&self, id: u32, serial: u32) {
        if let Some(shortcut) = self.bound.get(&id) {
            shortcut.consume_held(serial);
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
        &id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(shortcuts) = &mut state.shortcuts else {
            return;
        };
        let (phase, output) = match event {
            kestrel_shortcut_v1::Event::Output { name } => {
                shortcuts.output = Some(name);
                return;
            }
            kestrel_shortcut_v1::Event::Pressed { serial, .. } => {
                state.last_serial = serial;
                (ShortcutPhase::Pressed, shortcuts.output.take())
            }
            kestrel_shortcut_v1::Event::Released { .. } => (ShortcutPhase::Released, None),
            kestrel_shortcut_v1::Event::Cancelled => (ShortcutPhase::Cancelled, None),
            _ => return,
        };
        state.changes.shortcuts.push(ShortcutEvent {
            id,
            phase,
            output,
            serial: state.last_serial,
        });
    }
}

impl Dispatch<KestrelShortcutManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &KestrelShortcutManagerV1,
        event: kestrel_shortcut_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let kestrel_shortcut_manager_v1::Event::LockKeys {
            caps_lock,
            num_lock,
        } = event
        {
            state.changes.lock_keys = Some(LockKeys {
                caps_lock: caps_lock != 0,
                num_lock: num_lock != 0,
            });
        }
    }
}
