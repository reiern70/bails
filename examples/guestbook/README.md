# Guestbook

The messages visitors left, newest first, a page at a time, and a form to sign it, in English, Spanish, French and
German.

```sh
cargo run --example guestbook
```

Then open <http://127.0.0.1:3000/>. The browser's languages choose among English, Spanish, French and German, any
other getting English, until the links at the top choose one. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`.

## What it shows

- Data loaded for each request and never stored. The entries live in a `Guestbook`, kept in memory, which stands for a
  database ([`src/store.rs`](src/store.rs)). The application does not own it: in [`src/main.rs`](src/main.rs) a layer
  in front of the application puts it into every request's extensions, as it would a database pool. The page is a
  `DataPage` ([`src/lib.rs`](src/lib.rs)): its state keeps only which page of the entries it shows, and it loads those
  entries for each request. So the stored state stays small, and the page shows what the guestbook holds now.
- A form, whose fields write through lenses into the page's state, the entry being written (`draft`): a `TextField`
  for the name and a `TextArea` for the message, both required and with a `Length` at most, and a `Button` whose
  handler adds the entry once both passed their checks. A submit the form refuses loads the page whole, the state as
  it was, with the messages in the `FeedbackPanel` and each field showing what was typed, marked `aria-invalid`. One
  it takes thanks the visitor with a success message, and is answered by Ajax with the feedback, the form and the
  book, through the form's `on("submit", …)`.
- The form's messages as texts: the labels (`form-name-label`), the messages of a field's own
  (`form-name-required`), and one the application words for every form (`too-long`, in `en.ftl` and the other languages').
- A typed session (`AppBuilder::session::<Visitor>()`), which keeps the name the visitor signed with last, so a fresh
  visit fills it in.
- A list, a `ListView` with a row per entry, each row's path ending in its entry's id (`book:entries:42:name`), and a
  link in each row that removes its entry from the guestbook.
- A pager, whose links are enabled only where there is a page to go to, shown only when there is more than one page.
- Ajax: removing an entry and going from page to page update the `book` alone, the part of the page that shows the
  entries. The handlers add it to the answer (`cx.add("book")`), which brings it rendered from the entries loaded
  again after the handler. A `ListView` writes only its rows, so the update is of a `Container` around it. Without
  JavaScript the same links load the page's new version whole.
- Texts in [Fluent](https://projectfluent.org) bundles, in [`texts/`](texts/): the application's in `en.ftl`,
  `es.ftl`, `fr.ftl` and `de.ftl`, and those of the template [`src/guestbook.html`](src/guestbook.html) in
  `en/guestbook.ftl` and the other languages' folders. The template writes most of them with `<bails:message key="…">`; those with a number, such as
  `{ $count } entries`, are labels of a text with arguments read from the page,
  `Label::text("count", |page: &View| Args::new().with("count", page.data().total))`, formatted in the language of
  each render, so a change of the language shows them in the new one.
- The language: each request gets the one the user chose with the page's links, English, Español, Français or Deutsch,
  which the session keeps (`cx.set_language`), or else the one its `Accept-Language` header asks for.
- A resource mounted at a URL of its own, `/entries.json`: the entries as JSON, to download, read from the same
  guestbook the page reads.

## Tests

[`tests/guestbook.rs`](tests/guestbook.rs) drives the application with the tester, in memory, with a guestbook of its
own in the requests' extensions: the order of the entries, the pages, signing it and the form's checks in two
languages, the name the session keeps, removing entries, what the Ajax answers update, the same without JavaScript,
changes made to the guestbook meanwhile, the languages, the language chosen, the download, and that every language
has every text the template uses (`Texts::check`).

```sh
cargo test -p guestbook
```
