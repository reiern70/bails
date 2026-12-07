# bails-template

The reader of [Bails](https://crates.io/crates/bails)' HTML templates: a small, strict HTML parser, the reading of a
template's `bails:id`s, `<bails:message>`s and `bails:message-…` attributes, layouts, heads, fragments and enclosures,
its white space (#184) and comments (#322), and the merging of a template with the layouts it extends. `bails-macros` reads templates with it when a crate compiles, and `bails` reads them again
with it in development mode, when a template's file changed (#255), so both read a template the same way.

It is a part of Bails, not an interface of its own: use `bails`, whose `#[template]` reads the templates.

[The repository](https://github.com/reiern70/bails) · Licensed under the Apache License, Version 2.0.
