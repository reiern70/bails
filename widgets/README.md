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

This folder holds no code of the widgets:

- `vendor/`: `@antilia/core`, packed from a tag of Advanced Widgets, `antilia-core-<tag>.tgz`, the only tarball here.
- `scripts/assets.mjs`: copies the tarball's `dist/bails` into the crate, as it is: the scripts of the widgets, the
  chunks they share and the style sheets, with the themes (`themes.css`) and the looks (`look.css`, and the looks of
  Bootstrap and daisyUI), into `crates/antilia-widgets/assets/`; their table, from the build's `manifest.json`, into
  `crates/antilia-widgets/src/assets.rs`; the themes, each one's name and whether it is dark, and the looks, the
  aspects, each part with its aspect and each look's classes for it, with the `Part` constants, from the build's
  `looks.json`, into `crates/antilia-widgets/src/tables.rs`; and the fixtures of the widgets' options into
  `crates/antilia-widgets/tests/fixtures/`. All are committed, so building Bails needs no Node. With `--check`, which CI
  runs, it fails unless they are those of the tarball and the tarball is a tag's.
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

## The contract

What the glue knows of Bails is the client's interface (`Bails.fire`, `register`, `onNodeAdded`, `onNodeRemoving`,
`onMessage`, and the meta elements `bails-state` and `bails-token`), whose source is
[`docs/ajax-protocol.md`](../docs/ajax-protocol.md) and whose types Advanced Widgets keeps in
`src/bails/bails-client.d.ts`; and the JSON the Rust side writes: each widget's options (`ClipboardOptions`,
`DataTableConfig`, `TabsOptions`, …) and a table's rows (`DataTableData`, with its `Navigation`). Of those, Advanced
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
scripts of this folder are Bails', under the Apache License, Version 2.0, too.
