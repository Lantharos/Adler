use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::ext::IdentExt;
use syn::{Attribute, Error, Expr, FnArg, Ident, ItemFn, Lit, Meta, Pat, Result, ReturnType};

pub(crate) fn expand(attributes: TokenStream, function: ItemFn) -> Result<TokenStream> {
    if !attributes.is_empty() {
        return Err(Error::new_spanned(attributes, "#[command] takes nothing"));
    }
    if !function.sig.generics.params.is_empty() {
        return Err(Error::new_spanned(
            &function.sig.generics,
            "a command can't be generic, since the interface has to know what it takes",
        ));
    }
    let mut names = Vec::new();
    let mut types = Vec::new();
    for input in &function.sig.inputs {
        let FnArg::Typed(input) = input else {
            return Err(Error::new_spanned(
                input,
                "a command can't be a method. Take `State` for what it works with",
            ));
        };
        let Pat::Ident(pattern) = &*input.pat else {
            return Err(Error::new_spanned(
                &input.pat,
                "an argument of a command needs a plain name, which is its name in TypeScript too",
            ));
        };
        names.push(pattern.ident.unraw().to_string());
        types.push(&input.ty);
    }
    let variables: Vec<_> = (0..names.len())
        .map(|index| format_ident!("argument_{index}", span = Span::mixed_site()))
        .collect();
    let app = Ident::new("app", Span::mixed_site());
    let arguments = Ident::new("arguments", Span::mixed_site());
    let vis = &function.vis;
    let ident = &function.sig.ident;
    let name = ident.unraw().to_string();
    let docs = docs(&function.attrs);
    let returns = match &function.sig.output {
        ReturnType::Default => quote!(()),
        ReturnType::Type(_, returned) => quote!(#returned),
    };
    let answer = quote!(::adler::interop::Returned::<#returns>::answer);
    let start = match function.sig.asyncness {
        Some(_) => quote! {
            ::adler::interop::Working::Waiting(::std::boxed::Box::pin(async move {
                #answer(#ident(#(#variables),*).await)
            }))
        },
        None => quote!(::adler::interop::Working::Done(#answer(#ident(#(#variables),*)))),
    };
    Ok(quote! {
        #function

        #[allow(non_camel_case_types)]
        #[doc(hidden)]
        #vis struct #ident {}

        const _: () = {
            use ::adler::interop::{Describe as _, Plain as _};

            impl ::adler::interop::Command for #ident {
                #[allow(unused_mut, unused_variables)]
                const INFO: ::adler::interop::CommandInfo = ::adler::interop::CommandInfo::new(
                    #name,
                    |#app: ::adler::App, mut #arguments: ::adler::interop::Arguments| {
                        #(
                            let #variables = match #arguments.take::<#types>(&#app, #names) {
                                Ok(value) => value,
                                Err(reason) => return ::adler::interop::Working::Done(Err(reason)),
                            };
                        )*
                        #start
                    },
                    &[#(#docs),*],
                    &[#((#names, <#types as ::adler::interop::Argument>::DESCRIBE)),*],
                    ::adler::interop::Returned::<#returns>::DESCRIBE,
                );
            }
        };
    })
}

fn docs(attributes: &[Attribute]) -> Vec<String> {
    attributes
        .iter()
        .filter(|attribute| attribute.path().is_ident("doc"))
        .filter_map(|attribute| match &attribute.meta {
            Meta::NameValue(doc) => match &doc.value {
                Expr::Lit(text) => match &text.lit {
                    Lit::Str(text) => Some(text.value().trim().to_owned()),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        })
        .collect()
}
