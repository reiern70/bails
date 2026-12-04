# Guestbook

The messages visitors left, newest first, a page at a time, in English and Spanish.

```sh
cargo run --example guestbook
```

Then open <http://127.0.0.1:3000/>. The browser's languages choose between English and Spanish; any other gets English.
`BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`.

## What it shows

- Data loaded for each request and never stored. The entries live in a `Guestbook`, kept in memory, which stands for a
  database ([`src/store.rs`](src/store.rs)). The application does not own it: in [`src/main.rs`](src/main.rs) a layer
  in front of the application puts it into every request's extensions, as it would a database pool. The page is a
  `DataPage` ([`src/lib.rs`](src/lib.rs)): its state keeps only which page of the entries it shows, and it loads those
  entries for each request. So the stored state stays small, and the page shows what the guestbook holds now.
- A list, a `ListView` with a row per entry, each row's path ending in its entry's id (`entries:42:name`), and a link
  in each row that removes its entry from the guestbook.
- A pager, whose links are enabled only where there is a page to go to, shown only when there is more than one page.
- Texts in [Fluent](https://projectfluent.org) bundles, in [`texts/`](texts/): the application's in `en.ftl` and
  `es.ftl`, and those of the template [`src/guestbook.html`](src/guestbook.html) in `en/guestbook.ftl` and
  `es/guestbook.ftl`. The template writes most of them with `<bails:message key="…">`; those with a number, such as
  `{ $count } entries`, are written by a small component, `Text` ([`src/text.rs`](src/text.rs)). Each request gets the
  language its `Accept-Language` header asks for.

## Tests

[`tests/guestbook.rs`](tests/guestbook.rs) drives the application with the tester, in memory, with a guestbook of its
own in the requests' extensions: the order of the entries, the pages, removing entries, changes made to the guestbook
meanwhile, both languages, and that both have every text the template uses (`Texts::check`).

```sh
cargo test -p guestbook
```
