use std::fs::File;
use std::os::fd::OwnedFd;
use std::os::unix::fs::FileExt;
use std::time::{Duration, Instant};

use kbvm::lookup::LookupTable;
use kbvm::xkb::Context;
use kbvm::xkb::diagnostic::{Severity, WriteToStderr};
use kbvm::{Components, GroupIndex, Keycode, ModifierMask};
use smallvec::SmallVec;

use crate::input::compose::Compose;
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
    compose: Compose,
    raw: bool,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            table: None,
            components: Components::default(),
            delay: Duration::from_millis(500),
            interval: Some(Duration::from_millis(33)),
            repeat: None,
            compose: Compose::default(),
            raw: false,
        }
    }
}

const MAX_KEYMAP_BYTES: usize = 8 * 1024 * 1024;
const MIN_REPEAT_INTERVAL: Duration = Duration::from_millis(1);

impl Keyboard {
    pub(crate) fn set_keymap(&mut self, fd: OwnedFd, size: u32) {
        let size = size as usize;
        if size == 0 || size > MAX_KEYMAP_BYTES {
            return;
        }
        let mut bytes = vec![0; size];
        if File::from(fd).read_exact_at(&mut bytes, 0).is_err() {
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
        self.interval =
            (rate > 0).then(|| (Duration::from_secs(1) / rate as u32).max(MIN_REPEAT_INTERVAL));
    }

    /// Passes keys on as the keyboard sends them, without what they mean or repeats.
    pub(crate) fn set_raw(&mut self, raw: bool) {
        self.raw = raw;
        self.leave();
    }

    pub(crate) fn key(&mut self, code: u32, pressed: bool, events: &mut Vec<InputEvent>) {
        if self.raw {
            events.push(InputEvent::RawKey { code, pressed });
            return;
        }
        let keycode = Keycode::from_evdev(code);
        let Some(table) = &self.table else {
            return;
        };
        let repeats = table.repeats(keycode);
        let typed: SmallVec<[Key; 1]> = self.lookup(keycode, false).collect();
        let before = events.len();
        if pressed {
            events.extend(
                typed
                    .into_iter()
                    .filter_map(|key| self.compose.press(key))
                    .map(InputEvent::KeyPressed),
            );
        } else {
            events.extend(typed.into_iter().map(InputEvent::KeyReleased));
        }
        if pressed && repeats && self.interval.is_some() && events.len() > before {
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

    pub(crate) fn leave(&mut self) {
        self.repeat = None;
        self.compose.reset();
    }

    pub(crate) fn next_repeat(&self) -> Option<Instant> {
        self.repeat.as_ref().map(|repeat| repeat.next)
    }

    pub(crate) fn fire_repeats(&mut self, now: Instant, events: &mut Vec<InputEvent>) {
        let (Some(interval), Some(repeat)) = (self.interval, self.repeat.as_mut()) else {
            return;
        };
        if repeat.next > now {
            return;
        }
        let elapsed = now.saturating_duration_since(repeat.next);
        let step_nanos = interval.as_nanos().max(1);
        let steps = (elapsed.as_nanos() / step_nanos)
            .saturating_add(1)
            .min(u128::from(u32::MAX)) as u32;
        repeat.next += interval.saturating_mul(steps);
        let keycode = repeat.keycode;
        events.extend(self.lookup(keycode, true).map(InputEvent::KeyPressed));
    }

    fn lookup(&self, keycode: Keycode, repeat: bool) -> impl Iterator<Item = Key> + '_ {
        let modifiers = self.modifiers();
        let base = self.table.iter().find_map(|table| {
            let plain = ModifierMask::default();
            let mut typed = table
                .lookup(self.components.group, plain, keycode)
                .into_iter();
            typed.next()?.char()
        });
        self.table
            .iter()
            .flat_map(move |table| {
                table.lookup(self.components.group, self.components.mods, keycode)
            })
            .map(move |props| Key {
                agent: false,
                code: keycode.to_evdev(),
                keysym: props.keysym(),
                base: base.filter(|char| !char.is_control()),
                text: props
                    .char()
                    .filter(|char| !char.is_control())
                    .map(String::from),
                modifiers,
                repeat,
            })
    }

    pub(crate) fn modifiers(&self) -> Modifiers {
        let mods = self.components.mods;
        Modifiers {
            shift: mods.contains(ModifierMask::SHIFT),
            ctrl: mods.contains(ModifierMask::CONTROL),
            alt: mods.contains(ModifierMask::MOD1),
            logo: mods.contains(ModifierMask::MOD4),
        }
    }
}
