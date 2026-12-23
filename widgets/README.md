# The browser side of the widgets

The browser side of the widgets of antilia-widgets, Bails' own (#400): the server renders each widget, in the markup
the style sheets of `crates/antilia-widgets/assets/` draw, and a small module does in the browser what only the browser
can. The style sheets, themes and looks were taken once from Advanced Widgets, as were the modules in `src/rendered/`,
each standing alone but for its one export; they are edited here now. The Rust side, which writes each widget's
element and brings its module and style sheets into the page, is [`crates/antilia-widgets`](../crates/antilia-widgets/);
its tables of the assets, `src/assets.rs`, and of the themes and looks, `src/tables.rs`, follow the style sheets.

## The widgets rendered on the server

Each has its module in `src/<widget>.ts`, plain TypeScript with no export and no dependency, whose only imports are of
the code the modules share, in `src/shared/`: `shared/listbox.ts`, the list a drop-down or an auto-complete opens, its
place, its active option, its chips and the changes the server refuses. The build puts what a module imports into it, so
each built module still stands alone, with its own copy. A module reads the elements the server writes, by their
`data-antilia-*` attributes, and talks to the page through the Bails client's interface, `window.Bails` (`fire`,
`register`, `onNodeAdded`, `onNodeRemoving` and the topics of `Event`; `src/bails.d.ts`). It writes no markup from text,
only moves the server's elements, sets their attributes and classes, clones its `<template>`s and sets texts with
`textContent`, so it runs under the pages' strict Content Security Policy (#183), and a page without JavaScript still
shows what the server rendered: the tabs' links, and their menu's, and the menu's links are followed then, a dialog open
shows over the page, a drop-down is the `<select>` the form sends, an auto-complete the `<input>` of its keys, and a
date picker the browser's own `<input type="date">`, which `dropdown.css`, `autocomplete.css` and `date-picker.css` of
`crates/antilia-widgets/assets/server/` show in place of their buttons, fields, lists and calendars under
`@media (scripting: none)`; a button that copies, which has nothing to do without them, `clipboard.css` there hides;
and an upload field shows its file input, whose files the form sends whole, and the uploads it holds
(`uploader.css`). A dialog's width, the position of a dragged dialog and that of a list or a calendar are set
through the CSSOM too, never in a `style` attribute. An auto-complete's module asks the component's resource for its
choices with `fetch`, at the URL the server wrote, of the page's own origin, and reads the answer as data, never as
markup. An upload field's module sends its files in pieces over tus to the URL the server wrote, takes the URL of an
upload only on the page's own origin and below it, and remembers the uploads not finished in `localStorage`, their URL
and what their file was, never the field's grant nor the request token.

- `scripts/build.mjs`: builds each module with Node alone, its types stripped (`stripTypeScriptTypes`), each import of
  `./shared/<file>.ts` replaced by that file in a function that gives back the names imported, and minified by the
  client's `minify.mjs`, into `crates/antilia-widgets/modules/<widget>.js`, committed, as the client's build is, so
  building Bails needs no Node; the crate serves it as `/_bails/widgets/modules/<widget>-<hash>.js`. With `--check`,
  which CI runs, it fails when a committed module is not the build of its source, as after a source changed without
  building it again.
- `test/`: the tests of the build, with Node's own runner.

```sh
cd widgets && npm ci && npm run check && npm test             # the modules' types, and the tests of their build
node widgets/scripts/build.mjs                               # after a change to src/
node widgets/scripts/build.mjs --check                       # the committed modules are the build of src/
```

A new widget comes in its own pull request: its module in `src/` and its name in `MODULES` of `scripts/build.mjs`; its
component in the crate, which renders it and asks for the module; and its tests, on the server and in a browser.

## The contract

What a module knows of Bails is the client's interface (`Bails.fire`, `register`, `onNodeAdded`, `onNodeRemoving`,
`onMessage`, and the meta elements `bails-state` and `bails-token`), whose source is
[`docs/ajax-protocol.md`](../docs/ajax-protocol.md); and the markup the Rust side writes. The crate's markup contracts,
`crates/antilia-widgets/tests/contracts/`, hold the states of a widget the server writes, which its tests build and
compare.

## License

The style sheets in `crates/antilia-widgets/assets/` and the modules in `src/rendered/` come from
[Advanced Widgets](https://github.com/reiern70/advanced-widgets) and are licensed under the
[Apache License, Version 2.0](../LICENSE); each says so in its first line. The
scripts and modules of this folder, and their build in `crates/antilia-widgets/modules/`, are Bails', under the Apache
License, Version 2.0, too.
