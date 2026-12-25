use std::sync::{LazyLock, Once};
use std::thread;

use kbvm::xkb::Context;
use kbvm::xkb::compose::{ComposeTable, FeedResult, State};
use kbvm::xkb::diagnostic::{Severity, WriteToStderr};
use kbvm::{Keysym, syms};

use super::Key;

const STANDARD: &str = "en_US.UTF-8";

static TABLE: LazyLock<Option<ComposeTable>> = LazyLock::new(|| {
    let context = Context::default();
    let diagnostics = (WriteToStderr, Severity::Error);
    let own = context.compose_table_builder().build(diagnostics);
    own.or_else(|| {
        let mut standard = context.compose_table_builder();
        standard.locale(STANDARD);
        standard.build(diagnostics)
    })
});

/// Reads the compose table while the first key is still on its way.
pub(crate) fn prepare() {
    static PREPARED: Once = Once::new();
    PREPARED.call_once(|| {
        thread::spawn(|| LazyLock::force(&TABLE));
    });
}

#[derive(Default)]
pub(crate) struct Compose {
    state: Option<State>,
    pending: Vec<Keysym>,
}

impl Compose {
    pub(crate) fn reset(&mut self) {
        self.state = None;
        self.pending.clear();
    }

    pub(crate) fn press(&mut self, mut key: Key) -> Option<Key> {
        let table = TABLE.as_ref();
        let Some(table) =
            table.filter(|_| !key.modifiers.ctrl && !key.modifiers.alt && !key.modifiers.logo)
        else {
            return Some(key);
        };
        let state = self.state.get_or_insert_with(|| table.create_state());
        match table.feed(state, key.keysym) {
            None => Some(key),
            Some(FeedResult::Pending) => {
                self.pending.push(key.keysym);
                None
            }
            Some(FeedResult::Composed { string, keysym }) => {
                self.pending.clear();
                key.text = string
                    .map(str::to_owned)
                    .or_else(|| keysym?.char().map(String::from));
                key.keysym = keysym.unwrap_or(syms::NoSymbol);
                Some(key)
            }
            Some(FeedResult::Aborted) => {
                let text: String = self
                    .pending
                    .drain(..)
                    .filter_map(|sym| spacing(table, sym))
                    .collect();
                if matches!(key.keysym, syms::BackSpace | syms::Escape) {
                    return None;
                }
                if table.feed(state, key.keysym) == Some(FeedResult::Pending) {
                    self.pending.push(key.keysym);
                    key.keysym = syms::NoSymbol;
                    key.text = Some(text).filter(|text| !text.is_empty());
                    return key.text.is_some().then_some(key);
                }
                if let Some(typed) = &mut key.text
                    && !typed.starts_with(char::is_control)
                {
                    typed.insert_str(0, &text);
                }
                Some(key)
            }
        }
    }
}

fn spacing(table: &ComposeTable, sym: Keysym) -> Option<&str> {
    let mut state = table.create_state();
    table.feed(&mut state, sym)?;
    match table.feed(&mut state, syms::space)? {
        FeedResult::Composed { string, .. } => string,
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Modifiers;

    fn typed(syms: &[Keysym]) -> String {
        let mut compose = Compose::default();
        syms.iter()
            .filter_map(|&keysym| {
                compose.press(Key {
                    agent: false,
                    keysym,
                    text: keysym.char().map(String::from),
                    modifiers: Modifiers::default(),
                    repeat: false,
                })
            })
            .filter_map(|key| key.text)
            .collect()
    }

    #[test]
    fn dead_keys_type_what_they_make() {
        assert_eq!(typed(&[syms::dead_circumflex, syms::e]), "ê");
        assert_eq!(typed(&[syms::dead_circumflex, syms::space]), "^");
        assert_eq!(typed(&[syms::Multi_key, syms::s, syms::s]), "ß");
    }

    #[test]
    fn a_dead_key_nothing_goes_with_keeps_its_accent() {
        assert_eq!(typed(&[syms::dead_circumflex, syms::x]), "^x");
        assert_eq!(
            typed(&[syms::dead_circumflex, syms::BackSpace, syms::x]),
            "x"
        );
    }
}
