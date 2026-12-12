use std::fs::File;
use std::io::Read;
use std::os::fd::OwnedFd;
use std::time::{Duration, Instant};

use kbvm::lookup::LookupTable;
use kbvm::xkb::Context;
use kbvm::xkb::diagnostic::{Severity, WriteToStderr};
use kbvm::{Components, GroupIndex, Keycode, ModifierMask};

use crate::input::{InputEvent, Key, Modifiers};

struct Repeat {
    keycode: Keycode,
    next: Instant,
}

pub(crate) struct Keyboard {
    table: Option<LookupTable>,
    components: Components,
    delay: Duration,
    interval: Option<Duration>,
    repeat: Option<Repeat>,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            table: None,
            components: Components::default(),
            delay: Duration::from_millis(500),
            interval: Some(Duration::from_millis(33)),
            repeat: None,
        }
    }
}

impl Keyboard {
    pub(crate) fn set_keymap(&mut self, fd: OwnedFd, size: u32) {
        let mut bytes = Vec::with_capacity(size as usize);
        if File::from(fd)
            .take(u64::from(size))
            .read_to_end(&mut bytes)
            .is_err()
        {
            return;
        }
        while bytes.last() == Some(&0) {
            bytes.pop();
        }
        self.table = Context::default()
            .keymap_from_bytes((WriteToStderr, Severity::Error), None, &bytes)
            .ok()
            .map(|keymap| keymap.to_builder().build_lookup_table());
    }

    pub(crate) fn set_modifiers(&mut self, pressed: u32, latched: u32, locked: u32, group: u32) {
        self.components.mods_pressed = ModifierMask(pressed);
        self.components.mods_latched = ModifierMask(latched);
        self.components.mods_locked = ModifierMask(locked);
        self.components.group_locked = GroupIndex(group);
        self.components.update_effective();
    }

    pub(crate) fn set_repeat(&mut self, rate: i32, delay: i32) {
        self.delay = Duration::from_millis(delay.max(0) as u64);
        self.interval = (rate > 0).then(|| Duration::from_secs(1) / rate as u32);
    }

    pub(crate) fn key(&mut self, code: u32, pressed: bool, events: &mut Vec<InputEvent>) {
        let keycode = Keycode::from_evdev(code);
        let Some(table) = &self.table else {
            return;
        };
        let repeats = table.repeats(keycode);
        for key in self.lookup(keycode, false) {
            events.push(if pressed {
                InputEvent::KeyPressed(key)
            } else {
                InputEvent::KeyReleased(key)
            });
        }
        if pressed && repeats && self.interval.is_some() {
            self.repeat = Some(Repeat {
                keycode,
                next: Instant::now() + self.delay,
            });
        } else if self
            .repeat
            .as_ref()
            .is_some_and(|repeat| repeat.keycode == keycode)
        {
            self.repeat = None;
        }
    }

    pub(crate) fn stop_repeat(&mut self) {
        self.repeat = None;
    }

    pub(crate) fn next_repeat(&self) -> Option<Instant> {
        self.repeat.as_ref().map(|repeat| repeat.next)
    }

    pub(crate) fn fire_repeats(&mut self, now: Instant, events: &mut Vec<InputEvent>) {
        let (Some(interval), Some(repeat)) = (self.interval, self.repeat.as_mut()) else {
            return;
        };
        let mut due = 0;
        while repeat.next <= now {
            repeat.next += interval;
            due += 1;
        }
        let keycode = repeat.keycode;
        if due > 0 {
            events.extend(self.lookup(keycode, true).map(InputEvent::KeyPressed));
        }
    }

    fn lookup(&self, keycode: Keycode, repeat: bool) -> impl Iterator<Item = Key> + '_ {
        let modifiers = self.modifiers();
        self.table
            .iter()
            .flat_map(move |table| {
                table.lookup(self.components.group, self.components.mods, keycode)
            })
            .map(move |props| Key {
                keysym: props.keysym(),
                text: props.char(),
                modifiers,
                repeat,
            })
    }

    fn modifiers(&self) -> Modifiers {
        let mods = self.components.mods;
        Modifiers {
            shift: mods.contains(ModifierMask::SHIFT),
            ctrl: mods.contains(ModifierMask::CONTROL),
            alt: mods.contains(ModifierMask::MOD1),
            logo: mods.contains(ModifierMask::MOD4),
        }
    }
}
