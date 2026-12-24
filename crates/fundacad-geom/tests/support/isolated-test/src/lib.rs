use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, ItemFn};

/// A libtest case whose body runs in a fresh invocation of the same executable.
/// `alone` runs no other case beside it, for a limit on the wall clock.
#[proc_macro_attribute]
pub fn isolated_test(args: TokenStream, input: TokenStream) -> TokenStream {
    let alone = match args.to_string().as_str() {
        "" => false,
        "alone" => true,
        other => panic!("isolated_test takes only `alone`, not `{other}`"),
    };
    let ItemFn { attrs, vis, sig, block } = parse_macro_input!(input as ItemFn);
    let name = &sig.ident;
    quote! {
        #[::core::prelude::v1::test]
        #(#attrs)*
        #vis #sig {
            crate::isolated::run(concat!(module_path!(), "::", stringify!(#name)), #alone, || #block)
        }
    }
    .into()
}
