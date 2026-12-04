# Counter

The smallest Bails application that does something: a page with a number, a link that adds one to it, and a link that
sets it back to zero, disabled while the number is zero.

```sh
cargo run --example counter
```

Then open <http://127.0.0.1:3000/>. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`.

## What it shows

- A template, [`src/counter.html`](src/counter.html), plain HTML whose `bails:id`s the `#[template]` macro checks at
  compile time against the components of [`src/lib.rs`](src/lib.rs): a `Label` and two `Link`s.
- The page's state, `Counter`, a plain `serde` struct: the only thing the application stores between requests. The
  components are built from it again for each request.
- A click, sent by the JavaScript client that every page loads, is a `POST` of the link's event. Its handler changes
  the state, which is stored as the page's next version, and the answer sends the browser there
  (post/redirect/get). So the page's URL names the version it shows: reloading shows the same number, and the back
  button the one before.
- A link enabled only while the state allows it (`enabled_when`).

## Tests

[`tests/counter.rs`](tests/counter.rs) drives the application with the tester, in memory, as a browser would: clicks,
reloads, the back button and fresh visits.

```sh
cargo test -p counter
```
