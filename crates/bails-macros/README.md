# bails-macros

The compile-time macros of [Bails](https://crates.io/crates/bails): `#[template]`, which reads an HTML template when
the crate compiles and writes a struct with a field for each `bails:id`, so a template and its code that disagree do
not build; and `lens!`, which writes a lens into a page's state from a path the compiler checks,
`lens!(Order => customer.address?.street)`.

Use them through `bails`, which re-exports both: `use bails::{lens, template};`.

[The repository](https://github.com/reiern70/bails) · Licensed under either of Apache License, Version 2.0 or MIT
license, at your option.
