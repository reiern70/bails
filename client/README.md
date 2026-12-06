# The JavaScript client

The browser side of Bails (#18): it sends the events the pages' elements name (`data-bails-on-click` and the like) by
Ajax, one at a time, and applies the answers: redirects and reloads, the page's new state and URL, updates by morphing
that keeps the focus, the caret and typed input, the focus, and calls of the functions the page's scripts registered;
and it sends the events those scripts fire (`Bails.fire`).
[docs/ajax-protocol.md](../docs/ajax-protocol.md) is its contract with the server, and its fixtures in `docs/ajax/` are
the tests' answers.

- `src/`: the client in TypeScript, without dependencies. `main.ts` makes it `window.Bails`. `debug.ts` and
  `debug-main.ts` are the development aids (#184), the log of the Ajax calls and the debug bar, built apart.
- `test/`: its tests, with Vitest in jsdom. Its tests in a real Chrome or Chromium, against Bails pages and the
  fixtures, are in [`crates/bails-browser-tests`](../crates/bails-browser-tests/) (#16).
- `scripts/build.mjs`: the build, without dependencies. Node strips the types (`module.stripTypeScriptTypes`), the
  modules are put into one function, and `scripts/minify.mjs` takes out the comments and the white space. It writes
  `crates/bails/assets/client.js`, which is committed, so building Bails needs no Node; the application serves it at
  `/_bails/client-<hash>.js`. It writes the development aids the same way into `crates/bails/assets/debug.js`, which
  only an application in development mode that asks for them serves, with the bar's style sheet,
  `crates/bails/assets/debug.css`.

The sources use only TypeScript that Node can strip (`erasableSyntaxOnly`), import the other modules as
`./<module>.ts`, and each declares its own top-level names; the build checks both.

With Node 24:

```sh
npm ci
npm run check   # types
npm test        # the tests, and that the committed build is the build of the sources
npm run build   # after a change to the sources
```
