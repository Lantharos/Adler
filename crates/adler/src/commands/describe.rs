use crate::interop::Type;
#[cfg(debug_assertions)]
use crate::interop::{DataType, Types};

/// How a value looks in TypeScript. Only development builds know.
#[derive(Clone, Copy)]
pub struct Describe {
    #[cfg(debug_assertions)]
    pub(crate) shape: Shape,
    /// Whether the interface passes a function that hears such values.
    #[cfg(debug_assertions)]
    pub(crate) heard: bool,
}

#[cfg(debug_assertions)]
#[derive(Clone, Copy)]
pub(crate) enum Shape {
    /// Never leaves Rust.
    Inside,
    Bytes,
    Json(fn(&mut Types) -> DataType),
}

#[cfg(debug_assertions)]
impl Describe {
    pub const INSIDE: Self = Self::of(Shape::Inside);
    pub const BYTES: Self = Self::of(Shape::Bytes);

    const fn of(shape: Shape) -> Self {
        Self {
            shape,
            heard: false,
        }
    }

    pub const fn json<T: Type + ?Sized>() -> Self {
        Self::of(Shape::Json(T::definition))
    }

    pub(crate) const fn heard(self) -> Self {
        Self {
            heard: true,
            ..self
        }
    }
}

#[cfg(not(debug_assertions))]
impl Describe {
    pub const INSIDE: Self = Self {};
    pub const BYTES: Self = Self {};

    pub const fn json<T: Type + ?Sized>() -> Self {
        Self {}
    }

    pub(crate) const fn heard(self) -> Self {
        self
    }
}
