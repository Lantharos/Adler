use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Error, Result};

pub(crate) fn expand(attributes: TokenStream, item: DeriveInput) -> Result<TokenStream> {
    if !attributes.is_empty() {
        return Err(Error::new_spanned(attributes, "#[data] takes nothing"));
    }
    let names = match &item.data {
        Data::Enum(_) => quote!(rename_all = "camelCase", rename_all_fields = "camelCase"),
        _ => quote!(rename_all = "camelCase"),
    };
    Ok(quote! {
        #[derive(
            ::adler::interop::serde::Serialize,
            ::adler::interop::serde::Deserialize,
            ::adler::interop::Type,
        )]
        #[serde(crate = "::adler::interop::serde", #names)]
        #[specta(crate = ::adler::interop::specta)]
        #item
    })
}
