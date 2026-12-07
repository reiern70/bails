# Antilia Widgets for Rust

`antilia-widgets`: the components of Antilia's Advanced Widgets ([its site](https://antiliacode.com),
[its repository](https://github.com/reiern70/advanced-widgets)) on [Bails](https://crates.io/crates/bails) pages:
dialogs, notifications, tabs, a wizard, a data table, drop-downs, date pickers, chips, auto-completes, a resumable
uploader, buttons that copy and a menu, a CRUD panel that lists, searches, creates, edits and deletes records with
them, and a theme editor, with their texts in English, German, Spanish and French. The inputs are form fields, which
convert and validate as Bails' own; the browser side is served by the application, under `/_bails/`.

The widgets become plain Bails components one by one, rendered on the server in the markup of Advanced Widgets, whose
style sheets, themes and looks draw them, with a small module of this crate's own in the browser: the notifications,
the tabs, the menu, the dialog, the drop-downs, the auto-completes, the chips, the date pickers, the buttons that
copy and the upload fields so far. The others are still drawn in the browser by Advanced Widgets' `@antilia/core`.

Bails is the core: the framework, which knows nothing of these widgets. This crate is a layer on top of it, as any
application's own components are.

The browser side, `@antilia/core` and its glue for Bails, is built by Advanced Widgets and is under the Apache License,
Version 2.0; the style sheets of the CRUD panel and of the theme editor, and the modules of the widgets rendered on
the server, are this crate's own.

[The repository](https://github.com/reiern70/bails) · Licensed under the Apache License, Version 2.0.
