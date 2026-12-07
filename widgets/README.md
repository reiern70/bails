# The browser side of the widgets

The components of Advanced Widgets in Bails pages (#23, #61): `@antilia/core` draws them, and its glue for Bails makes
it run in a Bails page. Both are TypeScript of [Advanced Widgets](https://github.com/reiern70/advanced-widgets), which
builds them for Bails (#119): the glue is in its `frontend/core/src/bails/` (the host of `@antilia/core` backed by the
Bails client, `window.Bails`; the mounter, which starts each widget on the elements that name it,
`data-antilia="<widget>"`, with their options, `data-antilia-options`, and destroys it when an update takes them out;
and a module per widget), its own style sheets and the looks in `frontend/core/styles/bails/`, and its build,
`frontend/core/scripts/build-bails.mjs`, writes `dist/bails/` into the packed `@antilia/core`. The Rust side, which
writes each widget's element and brings its script and style sheets into the page, is
[`crates/antilia-widgets`](../crates/antilia-widgets/).

The widgets become plain Bails components one by one (#229): the server renders each, in the markup Advanced Widgets'
style sheets draw, and a small module of Bails' own does in the browser what only the browser can. Those modules are
the only code of the widgets in this folder, written anew, with no code of Advanced Widgets; see
[The widgets rendered on the server](#the-widgets-rendered-on-the-server): the notifications, the tabs, the menu, the
dialog, the drop-downs, the auto-completes, the chips, the date pickers, the buttons that copy and the upload fields
so far.

For the others, this folder holds no code of the widgets:

- `vendor/`: `@antilia/core`, packed from a tag of Advanced Widgets, `antilia-core-<tag>.tgz`, the only tarball here.
- `scripts/assets.mjs`: copies the tarball's `dist/bails` into the crate, as it is: the scripts of the widgets, the
  chunks they share and the style sheets, with the themes (`themes.css`) and the looks (`look.css`, and the looks of
  Bootstrap and daisyUI), into `crates/antilia-widgets/assets/`; their table, from the build's `manifest.json`, into
  `crates/antilia-widgets/src/assets.rs`; the themes, each one's name and whether it is dark, and the looks, the
  aspects, each part with its aspect and each look's classes for it, with the `Part` constants, from the build's
  `looks.json`, into `crates/antilia-widgets/src/tables.rs`; and the fixtures of the widgets' options into
  `crates/antilia-widgets/tests/fixtures/`. All are committed, so building Bails needs no Node. With `--check`, which CI
  runs, it fails unless they are those of the tarball and the tarball is a tag's. It leaves out the widgets the server
  renders, `RENDERED`: their scripts, the chunks only they use, and their fixtures.
- `scripts/vendor.mjs <advanced-widgets checkout>`: installs, builds and packs the checkout's `@antilia/core` into
  `vendor/`, in place of the tarball there, and copies it as `scripts/assets.mjs` does: to try a change made in
  Advanced Widgets in the examples and the browser tests before it is released. Packed from a commit that no tag
  names, the tarball is `antilia-core-local-<commit>.tgz`, which `--check` refuses.

With Node 24, and nothing to install:

```sh
node widgets/scripts/assets.mjs --check                      # the assets are those of the vendored tarball
node widgets/scripts/assets.mjs                              # after the tarball changed
node widgets/scripts/vendor.mjs ../advanced-widgets          # pack a checkout of Advanced Widgets
```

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
date picker the browser's own `<input type="date">`, which the crate's `styles/no-script.css`, `styles/autocomplete.css`
and `styles/date-picker.css` show in place of their buttons, fields, lists and calendars under
`@media (scripting: none)`; a button that copies, which has nothing to do without them, `styles/clipboard.css` hides
there; and an upload field shows its file input, whose files the form sends whole, and the uploads it holds
(`styles/uploader.css`). A dialog's width, the position of a dragged dialog and that of a list or a calendar are set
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

A widget moves here in its own pull request: its module in `src/` and its name in `MODULES` of `scripts/build.mjs`; its
name in `RENDERED` of `scripts/assets.mjs`, which then leaves its script of Advanced Widgets out; its component in the
crate, which renders it and asks for the module; its case out of `tests/contract.rs`; and its tests, on the server and
in a browser.

## The contract

What the glue knows of Bails is the client's interface (`Bails.fire`, `register`, `onNodeAdded`, `onNodeRemoving`,
`onMessage`, and the meta elements `bails-state` and `bails-token`), whose source is
[`docs/ajax-protocol.md`](../docs/ajax-protocol.md) and whose types Advanced Widgets keeps in
`src/bails/bails-client.d.ts`; and the JSON the Rust side writes: each widget's options (`DataTableConfig`) and a table's rows (`DataTableData`, with its `Navigation`). Of those, Advanced
Widgets keeps a fixture per widget, `src/bails/fixtures/<widget>.json`, a few cases each, which its tests check against
the glue's types and start the widgets with; the crate's test `contract` builds each case with its struct and compares
the JSON, exactly. A field renamed, added or taken away on either side fails a test, not a page.

## Changing a widget's browser side, or its options

1. A pull request in Advanced Widgets: the change to the glue or the core, and, for a change of the options, to the
   widget's fixture. Try it in Bails with `scripts/vendor.mjs` on that branch: the examples, the browser tests and the
   test `contract`, with the Rust structs changed to match.
2. The owner releases a candidate of Advanced Widgets with it: a tag, such as `v11.0.0-RC13`.
3. A pull request in Bails: `scripts/vendor.mjs` on the checkout of that tag, which writes `vendor/antilia-core-<tag>.tgz`
   and the assets, the Rust side's change, and its tests. It merges only with a tag's tarball.

A new widget is the same: its module in `src/bails/widgets/`, its entry in `WIDGETS` of `build-bails.mjs` and its
fixture in Advanced Widgets; its Rust side here, whose `Widget::script` is the module's asset, and its case in
`tests/contract.rs`.

## License

The widgets' browser side, in `vendor/` and in `crates/antilia-widgets/assets/`, is part of
[Advanced Widgets](https://github.com/reiern70/advanced-widgets) and is licensed under the
[Apache License, Version 2.0](../LICENSE); every built script and style sheet says so in its first line. The
scripts and modules of this folder, and their build in `crates/antilia-widgets/modules/`, are Bails', under the Apache
License, Version 2.0, too.
