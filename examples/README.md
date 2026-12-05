# Examples

Small applications that show Bails at work, and act as the acceptance test of each version: their tests run with the
rest of the workspace's.

- [`counter`](counter/): a number, a label that shows it and links that change it, as a panel the page shows twice:
  over plain `POST` and over Ajax.
- [`guestbook`](guestbook/): the messages visitors left, a page at a time, loaded for each request from a store the
  application does not own, signed with a form that checks what it is sent, added, removed and paged through by Ajax, in English and Spanish, the language chosen kept in the
  session, and the entries as JSON from a resource of their own.

Each is a crate of the workspace, in a folder of its own: the application in `src/lib.rs`, its templates next to it,
`src/main.rs` serving it on Axum, and its tests, which drive it with the tester (`bails-test`), in `tests/`. Run one from
the workspace's root:

```sh
cargo run --example counter
cargo run --example guestbook
```

Then open <http://127.0.0.1:3000/>. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`. Their tests:

```sh
cargo test -p counter -p guestbook
```

The JavaScript client's tests in a browser (`crates/bails-browser-tests`) click through them too, in a real Chrome or
Chromium.
