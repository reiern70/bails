# Antilia Widgets for Rust

`antilia-widgets`: the components of Antilia's Advanced Widgets ([its site](https://antiliacode.com),
[its repository](https://github.com/reiern70/advanced-widgets)) on [Bails](https://crates.io/crates/bails) pages, drawn
in the browser by its `@antilia/core`: dialogs, notifications, tabs, a wizard, a data table, drop-downs, date pickers,
chips, auto-completes, a resumable uploader, buttons that copy and a menu, and a CRUD panel that lists, searches,
creates, edits and deletes records with them, with their texts in English, German, Spanish and French. The inputs are
form fields, which convert and validate as Bails' own; the browser side is served by the application, under `/_bails/`.

Bails is the core: the framework, which knows nothing of these widgets. This crate is a layer on top of it, as any
application's own components are.

The browser side, `@antilia/core` and its glue for Bails, is built by Advanced Widgets and is under the Apache License,
Version 2.0; the CRUD panel's style sheet is this crate's own.

[The repository](https://github.com/reiern70/bails) · Licensed under either of Apache License, Version 2.0 or MIT
license, at your option.
