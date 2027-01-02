//! The attributes of [`adler`](https://github.com/Lantharos/Adler), which re-exports them.

mod command;
mod data;

use proc_macro::TokenStream;
use syn::{DeriveInput, ItemFn, parse_macro_input};

/// Lets the interface call a function.
///
/// It takes any values the interface can send and, in any place, `App`, `State<T>` and
/// `Channel<T>`. It can be async. When it returns a `Result`, an error fails the call with the
/// error's message.
///
/// ```ignore
/// /// Adds a note to the top.
/// #[command]
/// async fn add(notes: State<Notes>, text: String) -> Result<Note, Error> {
///     notes.add(text).await
/// }
/// ```
///
/// `adler::commands![add]` lists it for the app. In TypeScript it is `add("…")`, with the same
/// documentation.
#[proc_macro_attribute]
pub fn command(attributes: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as ItemFn);
    command::expand(attributes.into(), function)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Lets a struct or enum go to the interface and back. Its fields are in camelCase there.
///
/// It stands for `Serialize`, `Deserialize` and `adler::Type`. Derive those yourself for a type that
/// only goes one way or needs other names.
#[proc_macro_attribute]
pub fn data(attributes: TokenStream, item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as DeriveInput);
    data::expand(attributes.into(), item)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
