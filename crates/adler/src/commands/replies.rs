use std::fmt::Display;
use std::marker::PhantomData;

use adler_shell::Payload;
use serde::Serialize;

use super::{Answer, Describe};
use crate::interop::Type;

/// Bytes as they are, for pictures, sound and other files. The interface has them as a `Uint8Array`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bytes(pub Vec<u8>);

/// Something the interface can be given: every value that can be written as JSON, and [`Bytes`].
#[diagnostic::on_unimplemented(
    message = "the interface can't be given `{Self}`",
    note = "derive `serde::Serialize` and `adler::Type` for it, or put `#[adler::data]` on it"
)]
pub trait Reply {
    const DESCRIBE: Describe;

    fn payload(self) -> Payload;
}

impl<T: Serialize + Type> Reply for T {
    const DESCRIBE: Describe = Describe::json::<T>();

    fn payload(self) -> Payload {
        Payload::Json(crate::app::json(&self))
    }
}

impl Reply for Bytes {
    const DESCRIBE: Describe = Describe::BYTES;

    fn payload(self) -> Payload {
        Payload::Bytes(self.0)
    }
}

/// What a command's function returns, which `#[command]` looks at to tell commands that can fail
/// from ones that can't.
pub struct Returned<T>(PhantomData<T>);

/// For commands that return a `Result`.
pub trait Fallible {
    type Value: Reply;
    const DESCRIBE: Describe;

    fn answer(self) -> Answer;
}

impl<T: Reply, E: Display> Fallible for Result<T, E> {
    type Value = T;
    const DESCRIBE: Describe = T::DESCRIBE;

    fn answer(self) -> Answer {
        self.map(Reply::payload).map_err(|error| error.to_string())
    }
}

impl<T: Fallible> Returned<T> {
    pub const DESCRIBE: Describe = T::DESCRIBE;

    pub fn answer(value: T) -> Answer {
        value.answer()
    }
}

/// For commands that return anything else.
pub trait Plain<T> {
    const DESCRIBE: Describe;

    fn answer(value: T) -> Answer;
}

impl<T: Reply> Plain<T> for Returned<T> {
    const DESCRIBE: Describe = T::DESCRIBE;

    fn answer(value: T) -> Answer {
        Ok(value.payload())
    }
}
