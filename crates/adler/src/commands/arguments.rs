use adler_shell::Call;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::{Bytes, Describe, Reply};
use crate::interop::Type;
use crate::{App, Channel, State};

/// What the interface passed to a command.
pub struct Arguments {
    values: Map<String, Value>,
    bytes: Vec<(String, Vec<u8>)>,
}

impl Arguments {
    pub(crate) fn new(call: Call) -> Self {
        Self {
            values: serde_json::from_str(&call.values).unwrap_or_default(),
            bytes: call.bytes,
        }
    }

    /// Takes a value of Adler's own commands, which have no TypeScript written for them.
    pub(crate) fn value<T: DeserializeOwned>(&mut self, name: &str) -> Result<T, String> {
        let value = self.values.remove(name).unwrap_or_default();
        T::deserialize(value).map_err(|error| format!("`{name}` isn't right: {error}"))
    }

    pub fn take<T: Argument>(&mut self, app: &App, name: &'static str) -> Result<T, String> {
        T::take(self, app, name)
    }
}

/// Something a command can take: every value the interface can send, [`App`], [`State`],
/// [`Channel`] and [`Bytes`].
#[diagnostic::on_unimplemented(
    message = "a command can't take `{Self}`",
    label = "the interface can't send this",
    note = "derive `serde::Deserialize` and `adler::Type` for it, or put `#[adler::data]` on it"
)]
pub trait Argument: Sized {
    const DESCRIBE: Describe;

    fn take(arguments: &mut Arguments, app: &App, name: &'static str) -> Result<Self, String>;
}

impl<T: DeserializeOwned + Type> Argument for T {
    const DESCRIBE: Describe = Describe::json::<T>();

    fn take(arguments: &mut Arguments, _: &App, name: &'static str) -> Result<Self, String> {
        arguments.value(name)
    }
}

impl Argument for App {
    const DESCRIBE: Describe = Describe::INSIDE;

    fn take(_: &mut Arguments, app: &App, _: &'static str) -> Result<Self, String> {
        Ok(app.clone())
    }
}

impl<T: 'static> Argument for State<T> {
    const DESCRIBE: Describe = Describe::INSIDE;

    fn take(_: &mut Arguments, _: &App, _: &'static str) -> Result<Self, String> {
        crate::app::find().ok_or_else(|| {
            format!(
                "there is no {} yet: give it to `app.manage` in setup",
                std::any::type_name::<T>()
            )
        })
    }
}

impl<T: Reply> Argument for Channel<T> {
    const DESCRIBE: Describe = T::DESCRIBE.heard();

    fn take(arguments: &mut Arguments, app: &App, name: &'static str) -> Result<Self, String> {
        let id = arguments
            .values
            .remove(name)
            .and_then(|id| id.as_u64())
            .ok_or_else(|| format!("`{name}` takes a function"))?;
        Ok(Self::open(app.clone(), id as u32))
    }
}

impl Argument for Bytes {
    const DESCRIBE: Describe = Describe::BYTES;

    fn take(arguments: &mut Arguments, _: &App, name: &'static str) -> Result<Self, String> {
        let at = arguments
            .bytes
            .iter()
            .position(|(known, _)| known == name)
            .ok_or_else(|| format!("`{name}` takes a Uint8Array"))?;
        Ok(Self(arguments.bytes.swap_remove(at).1))
    }
}
