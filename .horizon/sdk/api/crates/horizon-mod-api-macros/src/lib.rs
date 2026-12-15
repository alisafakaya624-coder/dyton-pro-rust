//! Horizon Native Mod API procedural macros (`#[horizon_mod]`, `#[point]`, `#[replaceable]`).

use proc_macro::TokenStream;

/// Marks an `impl Hooks for Mod` block as the Horizon native mod entrypoint.
#[proc_macro_attribute]
pub fn horizon_mod(_attr: TokenStream, item: TokenStream) -> TokenStream {
    item
}

/// Marks a function as a Horizon hook point.
#[proc_macro_attribute]
pub fn point(_attr: TokenStream, item: TokenStream) -> TokenStream {
    item
}

/// Marks a function as replaceable by Horizon native mixins.
#[proc_macro_attribute]
pub fn replaceable(_attr: TokenStream, item: TokenStream) -> TokenStream {
    item
}
