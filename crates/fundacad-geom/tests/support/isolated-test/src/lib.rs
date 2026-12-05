use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, ItemFn};

/// A libtest case whose body runs in a fresh invocation of the same executable.
#[proc_macro_attribute]
pub fn isolated_test(_args: TokenStream, input: TokenStream) -> TokenStream {
    let ItemFn { attrs, vis, sig, block } = parse_macro_input!(input as ItemFn);
    let name = &sig.ident;
    quote! {
        #[::core::prelude::v1::test]
        #(#attrs)*
        #vis #sig {
            crate::isolated::run(concat!(module_path!(), "::", stringify!(#name)), || #block)
        }
    }
    .into()
}
