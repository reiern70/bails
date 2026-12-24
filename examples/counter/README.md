# Counter

The smallest Bails application that does something: a number, a link that adds one to it, and a link that sets it back
to zero, disabled while the number is zero. The page shows the counter twice: once over plain `POST`, once over Ajax.

```sh
cargo run --example counter
```

Then open <http://127.0.0.1:3000/>. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`.

## What it shows

- Templates, plain HTML whose `bails:id`s the `#[template]` macro checks at compile time against the components of
  [`src/lib.rs`](src/lib.rs): the page's, [`src/page.html`](src/page.html), and a panel's,
  [`src/counter.html`](src/counter.html), a `Label` and two `Link`s, which the page places twice.
- The page's state, `Counters`, a plain `serde` struct: the only thing the application stores between requests. The
  components are built from it again for each request.
- A click, sent by the JavaScript client that every page loads, is a `POST` of the link's event. Its handler changes
  the state, which is stored as the page's next version.
- Over plain `POST`, the handler does nothing else, and the answer sends the browser to the page's next version, which
  it loads whole (post/redirect/get).
- Over Ajax, the handler also adds the counter's panel to the answer (`cx.add(&AJAX)`), named by the `Handle` the
  page gives it (`.handle(AJAX)`), so a rename or a move breaks nothing. The answer then brings the panel alone,
  rendered from the changed state, for the client to put in place of the old one. The rest of the page stays as it is,
  and the browser's address still changes to the new version.
- Either way the page's URL names the version it shows: reloading shows the same numbers, and the back button the ones
  before. Without JavaScript, both counters work as the plain one.
- A link enabled only while the state allows it (`enabled_when`).
- Texts in English, Spanish, French and German, in [`texts/`](texts/): each template's in a bundle named after it,
  `page.ftl` and `counter.ftl`, which its `<bails:message>`s look up in the language the browser's `Accept-Language`
  chooses. Bails writes that language in the page's `<html lang>`.

## Tests

[`tests/counter.rs`](tests/counter.rs) drives the application with the tester, in memory, as a browser would: clicks
by Ajax, with the components each answer updates, and without JavaScript; reloads, the back button and fresh visits.

```sh
cargo test -p counter
```
