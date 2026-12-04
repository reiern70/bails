# Guestbook

The messages visitors left, newest first, a page at a time, in English and Spanish.

```sh
cargo run --example guestbook
```

Then open <http://127.0.0.1:3000/>. The browser's languages choose between English and Spanish, any other getting
English, until the links at the top choose one.
`BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`.

## What it shows

- Data loaded for each request and never stored. The entries live in a `Guestbook`, kept in memory, which stands for a
  database ([`src/store.rs`](src/store.rs)). The application does not own it: in [`src/main.rs`](src/main.rs) a layer
  in front of the application puts it into every request's extensions, as it would a database pool. The page is a
  `DataPage` ([`src/lib.rs`](src/lib.rs)): its state keeps only which page of the entries it shows, and it loads those
  entries for each request. So the stored state stays small, and the page shows what the guestbook holds now.
- A list, a `ListView` with a row per entry, each row's path ending in its entry's id (`book:entries:42:name`), and a
  link in each row that removes its entry from the guestbook.
- A pager, whose links are enabled only where there is a page to go to, shown only when there is more than one page.
- Ajax: removing an entry and going from page to page update the `book` alone, the part of the page that shows the
  entries. The handlers add it to the answer (`cx.add("book")`), which brings it rendered from the entries loaded
  again after the handler. A `ListView` writes only its rows, so the update is of a `Container` around it. Without
  JavaScript the same links load the page's new version whole.
- Texts in [Fluent](https://projectfluent.org) bundles, in [`texts/`](texts/): the application's in `en.ftl` and
  `es.ftl`, and those of the template [`src/guestbook.html`](src/guestbook.html) in `en/guestbook.ftl` and
  `es/guestbook.ftl`. The template writes most of them with `<bails:message key="…">`; those with a number, such as
  `{ $count } entries`, are written by a small component, `Text` ([`src/text.rs`](src/text.rs)).
- The language: each request gets the one the user chose with the page's links, English or Español, which the session
  keeps (`cx.set_language`), or else the one its `Accept-Language` header asks for.
- A resource mounted at a URL of its own, `/entries.json`: the entries as JSON, to download, read from the same
  guestbook the page reads.

## Tests

[`tests/guestbook.rs`](tests/guestbook.rs) drives the application with the tester, in memory, with a guestbook of its
own in the requests' extensions: the order of the entries, the pages, removing entries, what the Ajax answers update,
the same without JavaScript, changes made to the guestbook meanwhile, both languages, the language chosen, the download,
and that both languages have every text the template uses (`Texts::check`).

```sh
cargo test -p guestbook
```
