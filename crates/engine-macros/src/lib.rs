//! #[tool]: writes a Tool from a function, so that writing a tool is writing a function.
//!
//! ```ignore
//! /// Gives back the number one below the given number.
//! #[tool]
//! pub fn count_down(number: &str) -> Result<String, String> { … }
//! ```
//!
//! keeps the function as it is and adds, beside it, `count_down::tool()`: a Tool named
//! `count_down`, described by the first line of the doc comment, whose argument is `number`, and
//! whose call runs the function. A function takes the tool's input as one `&str`, or nothing; it
//! gives back a `String` or a `Result<String, String>`.

use proc_macro::TokenStream;
use quote::quote;
use syn::{Expr, FnArg, ItemFn, Lit, Meta, Pat, parse_macro_input};

#[proc_macro_attribute]
pub fn tool(_given: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as ItemFn);
    let name = &function.sig.ident;
    let visible = &function.vis;
    let description = first_doc_line(&function);
    let args: Vec<String> = function
        .sig
        .inputs
        .iter()
        .filter_map(|input| match input {
            FnArg::Typed(typed) => match &*typed.pat {
                Pat::Ident(ident) => Some(ident.ident.to_string()),
                _ => None,
            },
            FnArg::Receiver(_) => None,
        })
        .collect();
    let call = match args.len() {
        0 => quote! { |_input: &str| ::engine::tool::Outcome::outcome(super::#name()) },
        1 => quote! { |input: &str| ::engine::tool::Outcome::outcome(super::#name(input)) },
        _ => {
            return syn::Error::new_spanned(&function.sig.inputs, "a tool takes its input as one &str, or nothing")
                .to_compile_error()
                .into();
        }
    };
    let named = name.to_string();
    quote! {
        #function

        #[doc = concat!("The tool `", #named, "`, written by #[tool].")]
        #[allow(non_snake_case)]
        #visible mod #name {
            pub fn tool() -> ::engine::tool::Tool {
                ::engine::tool::Tool {
                    name: #named.to_string(),
                    description: #description.to_string(),
                    args: vec![#(#args.to_string()),*],
                    call: ::engine::tool::at_once(#call),
                }
            }
        }
    }
    .into()
}

/// The first line of the doc comment that is not empty.
fn first_doc_line(function: &ItemFn) -> String {
    function
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("doc"))
        .filter_map(|attribute| match &attribute.meta {
            Meta::NameValue(pair) => match &pair.value {
                Expr::Lit(literal) => match &literal.lit {
                    Lit::Str(text) => Some(text.value().trim().to_string()),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        })
        .find(|line| !line.is_empty())
        .unwrap_or_default()
}
