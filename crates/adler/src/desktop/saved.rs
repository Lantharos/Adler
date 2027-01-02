use std::any::Any;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::app::{TopicInfo, json, replace};
use crate::interop::Type;
use crate::{App, Topic};

/// A value that is still there when the app opens again, such as its settings. It is a file in the
/// app's folder, starts as its `Default`, and is a [`Topic`] for the interface.
///
/// ```
/// # use adler::{App, Saved};
/// /// How the list looks.
/// static LOOK: Saved<Look> = Saved::new("look");
///
/// #[adler::data]
/// #[derive(Clone, Default)]
/// struct Look {
///     newest_first: bool,
/// }
///
/// #[adler::command]
/// fn sort(app: App, newest_first: bool) {
///     app.change(&LOOK, |look| look.newest_first = newest_first);
/// }
/// ```
///
/// Fields can come and go between versions: new ones start with their default, and what no longer fits
/// starts over.
pub struct Saved<T> {
    topic: Topic<T>,
}

impl<T> Saved<T> {
    /// `name` is the name of the topic, and of the file.
    #[track_caller]
    pub const fn new(name: &'static str) -> Self {
        Self {
            topic: Topic::new(name).from_setup(),
        }
    }
}

/// What can be saved: everything that has a default, and can be written as JSON and read again.
pub trait Savable: Serialize + DeserializeOwned + Default + Clone + Send + 'static {}

impl<T: Serialize + DeserializeOwned + Default + Clone + Send + 'static> Savable for T {}

impl<T: Savable + Type> Saved<T> {
    #[doc(hidden)]
    pub fn info(&self) -> TopicInfo {
        TopicInfo {
            load: Some(send::<T>),
            ..self.topic.info()
        }
    }
}

fn send<T: Savable>(app: &App, name: &'static str) {
    let value = app.with_saved(name, |known: &mut Known<T>| known.json.clone());
    app.send_json(name, value);
}

#[derive(Default)]
pub(crate) struct Kept {
    values: Mutex<HashMap<&'static str, Box<dyn Any + Send>>>,
    /// What still has to be written, by name.
    waiting: Mutex<BTreeMap<&'static str, String>>,
    writing: Mutex<()>,
}

struct Known<T> {
    value: T,
    json: String,
}

impl App {
    /// A saved value as it is now.
    pub fn saved<T: Savable>(&self, saved: &Saved<T>) -> T {
        self.with_saved(saved.topic.name(), |known: &mut Known<T>| {
            known.value.clone()
        })
    }

    /// Changes a saved value. The interface hears of it, and it is on the drive a moment later.
    pub fn change<T: Savable>(&self, saved: &Saved<T>, change: impl FnOnce(&mut T)) {
        let name = saved.topic.name();
        let changed = self.with_saved(name, |known: &mut Known<T>| {
            change(&mut known.value);
            let now = json(&known.value);
            (now != known.json).then(|| {
                known.json.clone_from(&now);
                self.send_json(name, now.clone());
                now
            })
        });
        let Some(now) = changed else {
            return;
        };
        let kept = &self.shared().desktop.saved;
        let mut waiting = kept.waiting.lock().unwrap();
        let first = waiting.is_empty();
        waiting.insert(name, now);
        if first {
            let app = self.clone();
            self.shared()
                .runtime
                .spawn_blocking(move || app.finish_saving());
        }
    }

    /// Writes what changed since the last time.
    pub(crate) fn finish_saving(&self) {
        let kept = &self.shared().desktop.saved;
        let _writing = kept.writing.lock().unwrap();
        let waiting = std::mem::take(&mut *kept.waiting.lock().unwrap());
        for (name, value) in waiting {
            let written = self
                .saved_path(name)
                .and_then(|path| replace(&path, &value));
            if let Err(error) = written {
                eprintln!("adler: \"{name}\" can't be saved: {error}");
            }
        }
    }

    fn with_saved<T: Savable, R>(
        &self,
        name: &'static str,
        work: impl FnOnce(&mut Known<T>) -> R,
    ) -> R {
        let mut values = self.shared().desktop.saved.values.lock().unwrap();
        let known = values.entry(name).or_insert_with(|| {
            let value: T = self.read_saved(name);
            Box::new(Known {
                json: json(&value),
                value,
            })
        });
        work(
            known
                .downcast_mut()
                .expect("one name saves one type of value"),
        )
    }

    fn read_saved<T: Savable>(&self, name: &str) -> T {
        let file = self.saved_path(name).and_then(std::fs::read);
        let file = match file {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return T::default(),
            file => file.map_err(|error| error.to_string()),
        };
        file.and_then(|bytes| serde_json::from_slice(&bytes).map_err(|error| error.to_string()))
            .map(fit)
            .unwrap_or_else(|error| {
                eprintln!("adler: \"{name}\" can't be read and starts over: {error}");
                T::default()
            })
    }

    fn saved_path(&self, name: &str) -> std::io::Result<PathBuf> {
        Ok(self.data_folder()?.join(format!("{name}.json")))
    }
}

/// Reads as much as still fits, on top of the defaults.
fn fit<T: Savable>(file: Value) -> T {
    let (Ok(Value::Object(defaults)), Value::Object(fields)) =
        (serde_json::to_value(T::default()), &file)
    else {
        return T::deserialize(file).unwrap_or_default();
    };
    let with = |mut base: Map<String, Value>, fields: &Map<String, Value>| {
        base.extend(fields.clone());
        T::deserialize(Value::Object(base.clone())).map(|value| (value, base))
    };
    if let Ok((value, _)) = with(defaults.clone(), fields) {
        return value;
    }
    if let Ok(value) = T::deserialize(&file) {
        return value;
    }
    let mut best = (T::default(), defaults);
    for (name, field) in fields {
        let one = Map::from_iter([(name.clone(), field.clone())]);
        if let Ok(better) = with(best.1.clone(), &one) {
            best = better;
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;
    use serde_json::json;

    use super::*;

    #[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
    struct Look {
        size: u32,
        name: String,
        accent: Option<String>,
    }

    impl Default for Look {
        fn default() -> Self {
            Self {
                size: 12,
                name: "plain".into(),
                accent: Some("blue".into()),
            }
        }
    }

    #[test]
    fn new_fields_start_with_their_default() {
        let look: Look = fit(json!({ "size": 14, "gone": true }));
        assert_eq!(
            look,
            Look {
                size: 14,
                ..Look::default()
            }
        );
    }

    #[test]
    fn only_what_no_longer_fits_starts_over() {
        let look: Look = fit(json!({ "size": "large", "name": "bold", "accent": null }));
        assert_eq!(
            look,
            Look {
                name: "bold".into(),
                accent: None,
                ..Look::default()
            }
        );
    }

    #[test]
    fn values_without_fields_are_read_whole() {
        assert_eq!(fit::<Vec<u32>>(json!([1, 2])), [1, 2]);
        assert_eq!(fit::<u32>(json!("two")), 0);
    }
}
