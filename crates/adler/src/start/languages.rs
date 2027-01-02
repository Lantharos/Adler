use std::sync::Mutex;

use serde::Serialize;

/// The topic the interface reads its messages from.
pub(crate) const MESSAGES: &str = "adler.messages";

const SOURCE: &str = "en";

/// An app's Fluent messages in one language.
#[derive(Clone, Copy, Debug)]
pub struct Language {
    pub tag: &'static str,
    pub source: &'static str,
}

/// The messages in use, as the interface gets them.
#[derive(Serialize)]
pub(crate) struct Messages {
    language: String,
    formats: String,
    source: String,
}

pub(crate) struct Languages {
    spoken: Mutex<&'static [Language]>,
    chosen: Mutex<Chosen>,
}

/// What the person wants to read.
struct Chosen {
    /// Languages, the most wanted one first.
    languages: Vec<String>,
    /// The language for dates and numbers, if it isn't the messages'.
    formats: Option<String>,
}

impl Languages {
    /// Picks the language the person prefers among the ones the app speaks.
    pub(crate) fn new(spoken: &'static [Language], chosen: Option<String>) -> Self {
        Self {
            spoken: Mutex::new(spoken),
            chosen: Mutex::new(Chosen {
                languages: chosen.map_or_else(requested, |tag| vec![tag]),
                formats: environment(&["LC_ALL", "LC_TIME", "LANG"]),
            }),
        }
    }

    pub(crate) fn current(&self) -> String {
        negotiate(
            &self.spoken.lock().unwrap(),
            &self.chosen.lock().unwrap().languages,
        )
    }

    pub(crate) fn messages(&self) -> Messages {
        let spoken = self.spoken.lock().unwrap();
        let chosen = self.chosen.lock().unwrap();
        let language = negotiate(&spoken, &chosen.languages);
        let source_of = |tag: &str| {
            spoken
                .iter()
                .find(|spoken| spoken.tag == tag)
                .map_or("", |spoken| spoken.source)
        };
        let mut source = source_of(SOURCE).to_owned();
        if language != SOURCE {
            source.push('\n');
            source.push_str(source_of(&language));
        }
        Messages {
            formats: chosen.formats.clone().unwrap_or_else(|| language.clone()),
            language,
            source,
        }
    }

    pub(crate) fn change(&self, tag: &str) -> Messages {
        *self.chosen.lock().unwrap() = Chosen {
            languages: vec![tag.to_owned()],
            formats: Some(tag.to_owned()),
        };
        self.messages()
    }

    /// Takes newer messages than the ones the app was built with.
    #[cfg(debug_assertions)]
    pub(super) fn replace(&self, spoken: &'static [Language]) -> Messages {
        *self.spoken.lock().unwrap() = spoken;
        self.messages()
    }
}

/// The first wanted language the app speaks: the same one, or else one with the same base. English
/// stands in for the rest. Pseudo-languages such as `en-XA` are always spoken, since the interface
/// makes them out of English.
fn negotiate(spoken: &[Language], wanted: &[String]) -> String {
    for tag in wanted {
        if tag.ends_with("-XA") || tag.ends_with("-XB") {
            return tag.clone();
        }
        let base = |tag: &str| tag.split('-').next().unwrap_or_default().to_lowercase();
        let found = spoken
            .iter()
            .find(|language| language.tag.eq_ignore_ascii_case(tag))
            .or_else(|| {
                spoken
                    .iter()
                    .find(|language| base(language.tag) == base(tag))
            });
        if let Some(language) = found {
            return language.tag.to_owned();
        }
    }
    SOURCE.to_owned()
}

fn requested() -> Vec<String> {
    let listed = std::env::var("LANGUAGE").unwrap_or_default();
    listed
        .split(':')
        .filter_map(tag)
        .chain(environment(&["LC_ALL", "LC_MESSAGES", "LANG"]))
        .collect()
}

fn environment(names: &[&str]) -> Option<String> {
    let value = names
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())?;
    tag(&value)
}

/// The language tag of a POSIX locale: `pt_BR.UTF-8` is `pt-BR`.
fn tag(locale: &str) -> Option<String> {
    let name = locale.split(['.', '@']).next()?;
    (!matches!(name, "" | "C" | "POSIX")).then(|| name.replace('_', "-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPOKEN: &[Language] = &[
        Language {
            tag: "en",
            source: "hello = Hello\nbye = Bye",
        },
        Language {
            tag: "pt-BR",
            source: "hello = Olá",
        },
        Language {
            tag: "de",
            source: "hello = Hallo",
        },
    ];

    fn picked(wanted: &[&str]) -> String {
        let wanted: Vec<_> = wanted.iter().map(|tag| tag.to_string()).collect();
        negotiate(SPOKEN, &wanted)
    }

    #[test]
    fn the_first_spoken_language_wins() {
        assert_eq!(picked(&["sq", "de-AT", "pt-BR"]), "de");
        assert_eq!(picked(&["pt"]), "pt-BR");
        assert_eq!(picked(&["sq"]), "en");
        assert_eq!(picked(&["en-XA"]), "en-XA");
    }

    #[test]
    fn english_comes_first_so_missing_messages_stay_readable() {
        let languages = Languages::new(SPOKEN, Some("en".into()));
        let messages = languages.change("de-AT");
        assert_eq!(messages.language, "de");
        assert_eq!(messages.formats, "de-AT");
        assert_eq!(messages.source, "hello = Hello\nbye = Bye\nhello = Hallo");
        assert_eq!(languages.current(), "de");
    }

    #[test]
    fn posix_locales_become_tags() {
        assert_eq!(tag("pt_BR.UTF-8").as_deref(), Some("pt-BR"));
        assert_eq!(tag("ca_ES@valencia").as_deref(), Some("ca-ES"));
        assert_eq!(tag("C.UTF-8"), None);
    }
}
