//! The compile-time macros of Bails: HTML templates (#2) and lenses (#4). Use them through the `bails` crate, which
//! re-exports them.
//!
//! Both are placeholders until their issues write them: using one is a compile error that names the issue.

use proc_macro::TokenStream;

/// Reads an HTML template at compile time and generates a typed markup struct with one field per `bails:id` (#2):
/// `#[template("counter.html")]`.
#[proc_macro_attribute]
pub fn template(args: TokenStream, item: TokenStream) -> TokenStream {
    let _ = (args, item);
    not_written_yet("#[template]", 2, ";")
}

/// Builds a lens from a path into the state, checked by the compiler (#4): `lens!(State => customer.name)`.
#[proc_macro]
pub fn lens(input: TokenStream) -> TokenStream {
    let _ = input;
    not_written_yet("lens!", 4, "")
}

fn not_written_yet(name: &str, issue: u32, end: &str) -> TokenStream {
    format!("::core::compile_error!(\"{name} is not written yet (#{issue})\"){end}")
        .parse()
        .expect("the error is valid Rust")
}
