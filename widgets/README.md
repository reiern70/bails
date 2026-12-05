# The browser side of the widgets

The components of Advanced Widgets in Bails pages (#23, #61): `@antilia/core` draws them, and this folder makes it run
in a Bails page. The Rust side, which writes each widget's element and brings its script and style sheets into the
page, is [`crates/bails-widgets`](../crates/bails-widgets/).

- `src/host.ts`: the host of `@antilia/core` (`setHost`) backed by the Bails client, `window.Bails`: the components hear
  of the elements an Ajax update adds and takes out, and of the messages the server pushes.
- `src/mount.ts`: the mounter. It starts a widget on each element that names it (`data-antilia="<widget>"`), with its
  options (`data-antilia-options`), when the page loads and when an update adds the element, and destroys it when an
  update takes the element out. It registers the widgets' functions with the client as `antilia.<widget>.<what>`,
  which an Ajax answer's `calls` name. When an update gives an element another look's classes, or the browser comes
  to prefer dark colors or light ones, it fits the scroll bars of `@antilia/core` inside it to the new look: they paint
  what is below them in the color their element had (#104); the rest of the widgets read the look's colors at once.
- `src/widgets/<widget>.ts`: a widget's module, which defines how it starts: `clipboard.ts`, the copy-to-clipboard
  button; `data-table.ts`, the data table; `dialog.ts`, the dialog the server opens and closes, which fires `close`
  when the user closes it; `notifications.ts`, the notifications, with `antilia.notifications.show`.
- `styles/look.css`: the looks, light, dark and the browser's, with the values of Advanced Widgets' themes: the
  widgets' colors, and the background and the text of the element under a look, such as the page's `<body>`.
- `styles/<widget>.css`: what a widget adds to `@antilia/core`'s style sheets in a Bails page, built after them (the
  `own` entries of `WIDGETS`): `clipboard.css`, the check mark in place of a copy button's label; `tabs.css`, the tabs
  written as links.
- `test/`: the tests, with Vitest in jsdom. Their tests in a real Chrome or Chromium, on the examples, are in
  [`crates/bails-browser-tests`](../crates/bails-browser-tests/).
- `scripts/build.mjs`: the build, with esbuild: an ES module for each widget, the code they share in chunks named with a
  hash of their content, so a page has one mounter whatever widgets it loads, each widget's style sheets and the
  looks. It writes them into `crates/bails-widgets/assets/`, and their table into `crates/bails-widgets/src/assets.rs`.
  Both are committed, so building Bails needs no Node; the tests check that they are the build of the sources.
- `vendor/`: `@antilia/core`, packed from the tag `v11.0.0-RC12` of Advanced Widgets (`frontend/core`: `npm ci`,
  `npx tsc -p tsconfig.build.json`, `npm pack`).

A new widget is a module in `src/widgets/`, an entry in `WIDGETS` in `scripts/build.mjs`, and its Rust side in the
crate, whose `Widget::script` is the module's asset.

With Node 24:

```sh
npm ci
npm run check   # types
npm test        # the tests, and that the committed build is the build of the sources
npm run build   # after a change to the sources
```

## License

`@antilia/core`, in `vendor/` and in the built modules, is part of
[Advanced Widgets](https://github.com/reiern70/advanced-widgets) and is licensed under the
[Apache License, Version 2.0](../LICENSE-APACHE); every built module says so in its first line. The rest of this folder
is Bails', under MIT or Apache-2.0.
