# Changelog

What changes in each version of Bails' crates: `bails`, `bails-template`, `bails-macros`, `bails-axum`, `bails-actix`,
`bails-poem`, `bails-rocket`, `bails-salvo`, `bails-test`, `bails-sqlx`, `bails-redis`, `antilia-widgets`,
`bails-crudifier` and `bails-convert`, which are released together, with one version.

Bails follows [Semantic Versioning](https://semver.org). Before 1.0, a minor version (0.1 to 0.2) may change
interfaces, and its entry here says what changed and how to move to it; a patch version (0.1.0 to 0.1.1) fixes without
breaking. The minimum supported Rust version is raised only in a minor version.

## Not yet released

### Security

- **Security**: a `Crud` refuses «Edit» and «Delete» on a row that `row_actions` leaves them out of, or disables them on
  (#1833). The row did not show them, but their event, sent by hand, still opened the dialog, and the record could be
  changed or deleted. `permits` was always checked. To do: nothing, unless a record was protected by `row_actions` alone
  in an application that runs 0.2.0 or older; check it there in the records' provider too.

### New, changed and corrected

- `bails-sqlx`: `Table::marks_deleted("deleted")` keeps the deleted rows of a table (#1826): a delete of `SqlCrud`
  writes `TRUE` into the column, with the same check of the version and the scopes and the same audit log, an insert
  writes `FALSE`, and every other statement leaves the marked rows out.
- `bails-sqlx`: `SqlCrud::scope_where` keeps the records to a condition with bound values, which a request may also go
  without (#1827), as the groups a user moderates, and every group for an administrator. A write that leaves the record
  out of the condition is `Forbidden`.
- `bails-sqlx`: `Join::searched` has the search look in the row a reference points at too (#1828), as the members of a
  group by the name, the login or the email of their user. A request that may not read the join does not search it.
- `bails-sqlx`: `Table::unlisted` names the columns the list does not read, such as an email's body or a secret's value
  (#1829), which only a record found by its key has.
- `bails-sqlx`: the feature `derive` turns on `sqlx`'s derives, as `#[derive(FromRow)]`, and `SqlResultExt` gives the
  error of a statement of your own as Bails' own (#1831): `sqlx::query(…).execute(&pool).await.or_failed()?`.
- `bails-sqlx`: `SqlCrud::after_save` and `SqlCrud::before_delete` take a hook that writes the rows of other tables in
  the record's transaction, with its id (#1830), as the moderators of a room. What the hook breaks, or refuses, leaves
  nothing written.
- `bails-sqlx`: on PostgreSQL, the groups by a month or a year no longer sort all the rows on disk (#1821).
- `bails-sqlx`: `SqlList::keyed_by("order_id")` keys the rows of a view by a column of whole numbers that tells them
  apart, in place of their number, so a sort or a search no longer numbers millions of rows first (#1820).
- An event that changes no rows has them counted once in place of twice (#1822): the next page, a page by its number, the
  rows a page and the opening of a record, where no handler of the application's runs. The providers of `bails-sqlx` do
  so by themselves; one of your own counts through `PageContext::counted`, and `PageContext::rows_unchanged` says it of
  a handler of your own.
- **Bails Widgets**: a required `Dropdown` whose state's value is none of its choices, as `None` without `None` among
  them, writes an empty option and shows its placeholder (#1841). The browser chose the first option by itself, so the
  form sent a choice nobody had made and `required` never refused it.
- `ComponentExt::with_resource_async` takes a handler that waits (#1860): a file kept in the database is read when it is
  asked for, by a component of a page that checked already who may have it, in place of a mounted `Resource`.
- `PageContext::page_key` gives the key of the page in its `init`, its `load` and its render (#1861), the one of
  `EventContext::page_key` and of what a `ConnectionListener` hears, so a page finds its own row among those connected.
  `PageContext::left_for_next_page` gives `load` what an event left for the page, so a `ListView` and a `visible_when`
  show it.
- An Ajax event that leaves the page's state as it was leaves the browser's URL as well (#1862): the first one gave a
  page just opened the URL of its version. It saved no version already, whatever the event. To do: nothing, unless a test
  or a script reads the version from the URL after such an event.
- The error of `EventContext::param` for a value longer than 4096 bytes says how to read it, and so does its
  documentation (#1863): with `cx.params().get(…)`.
- A page that takes events without a session, with `StatelessEvents`, keeps what Serde skips in the state its `init` made
  for the event's handler and for its components' resources (#1864): the token of a link in a `#[serde(skip)]` field was
  empty there. A form that refuses its input, and an event that takes a component away, run `init` once more.
- In development, a page that shows no message left by `EventContext::message_on_next_page` logs a warning (#1865): it has
  no `FeedbackPanel` that takes it, as one with `Notifications` alone, and the message waited on without a word.
- An Ajax answer leaves out a row of a list that is gone once the page's data is loaded for it (#1866), as when another
  user deletes it right after the handler named it with `insert_inside` or `add_path`. The whole answer failed.
- The documentation of `DataPage::template` says what it is for, and how to give the markup of a template that extends
  a layout, with examples (#1867); the error of `PageContext::text` for a text it does not find names it.
- **Bails Widgets**: the style sheet of `Chart`, and of a `Crud` with a chart, is served (#1884). The page asked for it
  and got a 404, so the chart was black, its letters too large.
- **Bails Widgets**: a `ZonedDatePicker` keeps the moment there was when its form is saved with the same time, of the two
  a time has as the clocks go back (#1842); it was refused, or moved an hour back with `earlier_when_twice`. It shows
  both, with their offsets, for the user to choose, once it holds such a time or has refused it.
- `EventContext::message_for` takes a component's `Handle` too, `cx.message_for(&PASSWORD, Level::Error, "…")`, or its
  path as a text (#1844), where it took a `ComponentPath` alone. To do: nothing, unless its first argument was made by
  `.into()` or `.parse()`, whose type the compiler now has to be told.
- `FileField::max_size_of`, `FilesField::max_size_of` and `FilesField::max_total_of` read a limit from the page's state,
  such as a setting an administrator changes (#1845). To do, for a file field of your own that a `FilePicker` draws:
  implement `FileControl<S>`, whose `file_max_size` and `total_max_size` take the state, in place of `FileControl`.
- `TextChoices::text_key` is public: the key of a choice's text, for a label or a message outside the field, of the
  choices `choice_texts!` declares (#1846).
- **Bails Widgets**: a `Chart` draws a pie, `ChartKind::Pie`, with a legend of each part's value and share; `whole` says
  that its values are whole numbers, so its axis has no halves, as that of a `Crud`'s counts now; and `show_values`
  writes each value on its bar or point (#1885). To do: a `match` on `ChartKind` takes its new variant.
- **Bails Widgets**: a `Tree` made `multiple` selects several nodes at once, with Ctrl and Shift or the keys, and
  without JavaScript by its links; `TreeState::selection` has their keys (#1886).
- **Bails Widgets**: a `Tree` or a `TreeGrid` of rows of a database takes a `LoadedTree` of a `TreeSource`, whose roots
  and children are read `async`, for each request, those of closed branches never (#1887). A node of either kind is
  named in the user's language: a source has the request's context, and a `TreeProvider` asks `current::request()`.
- **Bails Widgets**: an `InfiniteList` made `upwards` shows the newest row last, as a chat or a log (#1888): it stays at
  its end as rows come, or where the user scrolled to, and loads the earlier ones as its top comes into sight.
- **Bails Widgets**: `QrCode` draws the QR code of a text as SVG (#1890), as a link or the `otpauth:` URI of a second
  factor, black on white in every theme; its page tells the text to nobody but the camera.
- **Bails Widgets**: `EventCalendar` shows events by month, week or day (#1889), each at its hour and those of the same
  time side by side, without JavaScript or a `style` attribute; its state's `days` are those whose events to load.
- A text can be read in the language of somebody else than who sent the request, as an email in its reader's:
  `Texts::text_in(&language, key, &args)`, of `cx.texts()` in a handler, `current::request()`'s `texts()` in a service,
  and `app.texts()` in a task without a request (#1868).
- In development, a panel's text that a plain key of the page or of its layout hides is logged, once, with both
  templates and the key that words it on purpose (#1869): a panel's `title` showed the layout's, and nothing said so.
- The texts can be edited in the application (#1870):
  - a `TextSource` whose `overrides` says so changes the texts of the others, one value or attribute at a time, where a
    text defined twice stays a problem otherwise;
  - `Texts::entries` lists them all, with their patterns and arguments;
  - `AsyncTextSource` is a source that waits, as for a query, given to `TextsBuilder::async_source` and read by
    `build_async`, and `SourceText::text` makes one of its texts from a key and a pattern;
  - `SharedTexts`, in every request's extensions and from `App::shared_texts`, has a handler read the texts again.
- `Texts::check` compares the arguments a text takes in each language, and finds those of a text a template uses, which
  gives none (#1871): `title = Rooms of { $owner }` passed it, and `App::reload_texts`, and the page answered 500. To
  do, where a language has no use for an argument the others take, other than the `label` and `input` of a validation's
  message: name it in a selector whose only variant is the default one.
- The guide of the CRUD panel (`docs/crud.md`) is one program that compiles, and CI runs its test (#1824). It gave the
  types of an older version, and told of a second table the page no longer has.
- **Bails Widgets**: in development, a table's cell that takes a field its rows do not have, as `{{public}}` of rows with
  `is_public`, fails the page (#1825), and the error names the column and the fields there are. The cell was empty, and
  nothing said so; it still is in production. To do: correct the templates the error names.
- **Bails Widgets**: a button among the fields of a `Crud`'s form that keeps the input or skips its checks, as an «Add a
  line», runs its handler on the record and leaves the dialog open (#1836); the panel saved the record, and closed. Enter
  in a field saves, though such a button comes before «Save».
- A rule of the application's own refuses to save or to delete a record with its reason, which the `Crud` shows in place
  of its own text (#1835): `Refusal::because(Text::new("last-product"))` in a provider's `Saved::Refused` or
  `Written::Refused`, or as the error of an `after_save` or a `before_delete` of `SqlCrud`. To do: `Written::Refused` holds
  a `Refusal` now, so match `Written::Refused(_)` and give `Written::Refused(Refusal::default())`; a `Refusal` written
  with its fields takes `reason: None`; `Written` is no longer `Copy`, nor are it, `Saved` and `Refusal` `Eq` and `Hash`.
- **Bails Widgets**: `Crud::permits_record` says of each record whether it may be edited or deleted (#1834), as an
  administrator's or the user's own: its row has no such action, and the panel asks again, of the record as it is
  stored, before it writes. `permits` says it of all of them.
- **Bails Widgets**: the columns of an `AntiliaTable`, so of a `Crud`, that opened without rows grow for those that come
  (#1832), as the first record added or a pushed one; their cells were cut, and «Delete» was out of sight, until the page
  loaded again.
- The guide of the CRUD panel tells how the choices of a form's field come from the database without a copy in the record
  (#1837): a `Loader` loads them for the request that shows or takes them, `Dropdown::new(…, Load::new(Suppliers, …))`
  with `.loads(Suppliers)`.
- **Bails Widgets**: a `Crud` that permits only `Write::Delete` needs no element and no component for the form's fields
  (#1838).
- **Bails Widgets**: `AntiliaTable::row_attributes` gives the whole row a class, or attributes, by its data (#1839), as
  `DataTable::row_attributes` does: that of a message that failed. Not for a table whose rows are read as JSON, which
  renders an error with it. A table of your own writes them with `TagAttributes::write_row`.
- The documentation of `Crud` tells how each of two panels of a page words its own dialogs, and that `confirm_discard`
  sees the changes of fields alone, until an element with `data-modified="true"` tells of others (#1840).
- **The page that answers a path, chosen at each request** (#1811), as Wicket's `getHomePage()` for a home page that
  depends on the user: `AppBuilder::mount_provider::<Home>("/")` mounts a `PageProvider`, whose `page` gives a mounted
  page with its parameters. The page answers at the provider's URL, without a redirect, with its own access, HTTPS and
  policy; its events and versions are of its own URL. A provider at `/` is the application's home page when none is
  named. In `bails-test`, `assert_page` and `params` know the page there.
- Choices of countries and of languages by their names, which an application no longer writes (#1847): the renderers
  `CountryNames` and `LanguageNames` show the codes of ISO 3166-1 and the tags of languages in the page's language, and
  their `values()` are all of them. And `sorted_by_label()` of every field of choices, those of Bails Widgets too, shows
  the choices in the order of their labels, as the page's language orders them, whatever renderer they have.
- Development warns of a `Button` with no form to submit, whose handler never runs (#1849): it wants a form around it,
  one named with `submits`, or to be a `Link`.
- `ButtonOptions::new("")` of Bails Widgets writes no empty label, which moved the template's text from the middle of a
  button drawn with `drawn_as_button` (#1855).
- `sign_in::AttemptLimit` limits the attempts at anything a form does, such as sending an email (#1874): each one counts,
  by a key and by the client's address, with a number for each. `EventContext::counted_address` is that address, and
  `sign_in::too_many_attempts()` the text of the refusal, in four languages.
- An Ajax update or insert of a component inside an `<svg>` or a `<math>` is read as SVG or MathML, and as HTML inside a
  `<foreignObject>` (#1812): a circle or a row of shapes vanished at its first update, without an error.
- A style sheet of `asset!` or `bails:asset` brings the files it names with relative URLs, its pictures, its fonts and
  the sheets it imports (#1813): each is compiled in and served, and the sheet has its URL with its hash. They were not
  found. To do: a file such a sheet names that is not there does not compile any more; put it next to the sheet, write
  its URL from the root, or make the sheet with `Asset::new`, which serves it as it is given.
- A template names a picture next to it in its markup alone, `<img alt="Shop" bails:asset="logo.png">` (#1814), and so a
  `<source>`, a `<video>`, its poster with `bails:asset-poster`, an `<audio>`, a `<track>`, an `<a>` to a file such as a
  PDF, a `<link rel="icon">` and a `<link rel="preload">`: the file is compiled in and served with its hash, in the form
  of the page's language and style. `bails-convert` writes it for the files in a `<wicket:link>`. `asset!` knows more
  extensions, as those of sound, video and PDF.
- `bails:srcset` on an `<img>` or a `<source>`, and `bails:imagesrcset` on a `<link rel="preload" as="image">`, put the
  application's base path before each path of the list, as `bails:src` does before its one (#1815). A list a browser
  would not read whole does not compile.
- `bails::format` writes a moment in a time zone, `DateTime::in_zone(moment, &zone)`, and `Arg::in_zone` gives it to a
  text; and a month with its year, `Month`: «December 2026», «diciembre de 2026» (#1872).
- A panel put inside a `Container`, as `Container::new(ChatPanel { … })`, which rendered nothing, is an error in
  development that says where, and a warning in production (#1850): the panel itself goes at the `bails:id`.
- An event of a component that was hidden since the page was shown runs nothing, as before, and brings the page as it is
  now in place of a bare `403` (#1851). One of a disabled component, or of one the access rule or a configure listener
  hides, is still `403`. To do: a test that expects the `403` of a hidden component looks at the page instead.
- `ChildrenOf` names the struct of an element with nested `bails:id`s without the types of what is in it (#1852), so a
  function gives back a row, a form or a dialog of a long `build`: `impl Children<S> + ChildrenOf<view::Rows>`, or
  `impl Component<S> + WithChildren<Children: ChildrenOf<view::Form>>`. The compiler says so where a function's
  `impl Component<S>` does not tell enough.
- `Label::optional` shows a value that may be missing (#1853): `Label::optional(|s: &Setting| s.updated.clone())`,
  nothing for `None`.
- **Bails Widgets**: the label of `ButtonOptions`, the title of a `CollapsiblePanel`, and the title of a `Chart` and the
  labels of its `Point`s take a `Text`, in the page's language, as well as a string (#1854). To do: `ButtonOptions::label`
  and `Point::label` hold a `MessageText`, made with `.into()` and read with `.plain()`, and `ButtonOptions` is no longer
  `Eq`.
- `EventContext::key` reads the key of a `keydown`, a `keyup` or a `keypress`, and whether Ctrl, Shift, Alt and Meta were
  held (#1857), for a field that takes a shortcut; it shows as `Ctrl+Shift+K`.
- `antilia-widgets`: `.confirm(Question::new(|_: &State| "Delete it?"))` on a link, a button or a form's submit button asks in a
  dialog before the click goes (#1858), with a title, a message and the texts of its buttons from the state or in the
  page's language. The page keeps no state for it and the server hears of nothing until the user confirms. Without
  JavaScript nothing asks.
- `antilia-widgets`: any component is dragged with `.draggable(id)` and takes what is dropped on it with `.on_drop(…)`, or
  before or after it, as an element of a list, with `.on_drop_beside(…)` (#1859), of `DragExt`; the page shows where it
  would go. `Tree::on_move` lets the user drag the nodes of a tree onto its branches. The browser needs JavaScript and a
  mouse for it, so give another way too.
- `EventContext::focus_path` finds a row of a `ListView` by its path, as `board:rows:7` (#1856); its element needs a
  `tabindex` to take the focus.
- `bails-test`: the tester loads the content of a lazy panel into its page (#1816), as Wicket's
  `AjaxLazyLoadPanelTester`: `load_lazy`, or `load_all_lazy` for all those of the page, `load_lazy_if_ready` and
  `load_lazy_within` for a panel with `ready_when`, and `assert_not_loaded`.
- `focus` and `focus_path` give the focus to the control of a widget that draws around one, a `Dropdown`, a `DatePicker`,
  an `Autocomplete` or a `Chips` (#1843): the element around it takes none, so it stayed where it was. In `bails-test`,
  `assert_focus`, `assert_attribute` and `assert_required` find that control too. To do: `assert_no_attribute` fails now
  for an attribute the control has.
- `App::sweep_connections_after` tells the connection listeners of the pages that broke off as if that much time had
  passed (#1883), so a test of an application built elsewhere need not wait for its `push_grace`.
- `bails-test`: what `fire_with` sends of a field, as its `on_update` takes it, stays in the tester's page (#1891), as
  in a browser: the form filled next sends it, where a test had to fill it in twice.
- The check of a `SignInPanel` can answer that the password is right and something is still owed (#1873), as a code, a new
  password or terms to accept: it redirects to the page of that step and gives `Checked::Owes`, and nobody is signed in
  until that page does it. `Credentials::stay` tells that page whether the user asked to stay signed in. To do: nothing,
  as a check may still give `Option<String>`.
- `AppBuilder::module_session::<S>("name")` keeps a type of a module's own in the session (#1875), beside the
  application's and the other modules', read and changed as those: `cx.session::<S>()`. Bails writes **session format 7**
  for it, which 0.2.0 does not read. To do, only where servers of both versions run at once: deploy first with
  `session_format(6)`, then without; `docs/hosting.md` says how.
- `App::end_session(&key)` ends the session of another user (#1876), as an administrator does: it is gone from the store,
  with its pages' states, and its open pages load again at once, on every server. A handler has the application from
  `current::request()`'s `app()`. `AccessContext::session_key` and `current::request()`'s `session_key` give the key too.
  To do, for a `SessionStore` of your own: write its `find`, without which `end_session` answers an error.
- `EventContext::push_to_others` pushes to the pages of a topic but the one whose handler it is (#1879), and
  `Pusher::send_but` leaves out the page of a key. That page is sent nothing, so it neither fires its event nor loads its
  data for it.
- `on_topic` gives its component's element an id, as `with_markup_id` does (#1877): its handler can render it again with
  `cx.add_self()`, which failed at the first push without it.
- `on_topic_async` takes a handler that waits, as one that asks the database (#1878). In development, a handler of the
  event `push` on a component that subscribes to topics logs a warning, as it never runs.
- A `PageConnection` tells who it is, where and since when (#1880): `session_data::<S>()`, what the session kept as the page
  connected; `params::<P>()`, the page's parameters, so which room `/room/{id}` is; `client_address()`; and `since()`.
- A page the browser left for another, or closed, is told gone to a `ConnectionListener` within some 2 seconds (#1881), no
  longer after the `push_grace`, which stays for a connection that broke: the page says that it goes. A user who clicks
  through three pages is no longer on all three. The client asks nothing more where no listener hears the connections.
- A page whose connection for pushes the access rule refuses, as after `Pusher::end_session`, goes to sign in without an
  error in the browser's console (#1882): the connection opens, says so and ends, where it was answered `403`. To do:
  nothing, unless a test or a script reads that `403`.

## 0.2.0 (2026-12-26)

The changes that correct security problems come first, then the ones that break code, then everything else. "To do" says
what an application has to change.

### Security

- **Security**: SVG and other XML answers get the Content Security Policy, `X-Frame-Options` and
  `Cross-Origin-Opener-Policy`, as HTML ones do (#1667). An SVG image opened by itself is a document that runs
  scripts, and had none of the three. Its policy has no nonce, so under the strict policy no script written in it
  runs; the image in an `<img>` shows as before.
- **Security**: a client can no longer pass for the trusted proxy with a second forwarded header (#1669). When
  `X-Forwarded-For` and `Forwarded` disagree, or one of them cannot be read, the client's address is not known, where
  it was the proxy's. To do: a handler that asks for the address has to do without it there.
- **Security**: a host that `X-Forwarded-Host` and `Forwarded` disagree on is not used (#1677). To do: have the proxy
  set or remove both headers; the documentation of `behind_proxy` says how.
- **Security**: on Rocket, `body_idle_timeout` covers the start of a URL-encoded form too (#1670), which Rocket reads
  before it routes the request, so a client that sent only the head held its connection as long as it liked. It takes
  a `Watched` listener, as the start page of `bails-rocket` shows.
- **Security**: `bails-actix` asks for `actix-http` 3.21.3 and `actix-web` 4.18.2 (#1676), as an older `actix-http`
  let a request be smuggled behind a chunked body. **It needs Rust 1.89** for that. Bails' own lock has `serde_json`
  and `ammonia` without their advisories too. To do, on any server: `cargo update`, as your own `Cargo.lock` decides
  which versions of those you have.
- **Crudifier**, security: the MCP server it writes leaves out more columns that look like secrets by their names, as
  `jwt`, `passhash` and `contrasena` (#1665). It stays a guess: look over the columns in `src/mcp/tables.rs`. An
  application generated before needs `cargo bails admin --update`.
- **Security**: the database crates are on `sqlx` 0.9, which takes the patched `libsqlite3-sys` (RUSTSEC-2026-0459) and
  `rsa` (RUSTSEC-2023-0071) (#1686). `bails-sqlx` and `bails-crudifier` need **Rust 1.94** for it, and so do the
  applications Crudifier writes and `antilia-widgets` with its feature `sqlx`; the other crates stay at their versions,
  1.88 for most. To do, in an application that uses `bails-sqlx`:
  - ask for `sqlx = "0.9.1"` in place of 0.8. The feature `sqlite` of `bails-sqlx` asks for the patched
    `libsqlite3-sys`, so the `Cargo.lock` of an application on 0.8 moves to it. `sqlx` alone still accepts the old one:
    run `cargo update -p libsqlite3-sys` if you use its SQLite without `bails-sqlx`, or if Cargo finds no version of
    `libsqlite3-sys` because the lock has `sqlx` 0.9 with the old one already. Another crate that links SQLite, as
    `rusqlite` does, has to take `libsqlite3-sys` 0.39 or 0.40 too.
  - wrap the SQL that is no literal in `sqlx::AssertSqlSafe(…)`, once you checked that no value of a request is written
    into it: `sqlx::query(AssertSqlSafe(saved_view_table::<Sqlite>("saved_view")))`.
  - the argument types of `sqlx` have no lifetime any more, which an `Encode` of your own may name.
  - `hostaddr` in a PostgreSQL URL is the address alone, and TLS checks the name of the host, as `libpq` does: a URL
    with `sslmode=verify-full` and no host but `hostaddr` needs the host's name too.
  - on MySQL and MariaDB the collation of a connection is the server's default for `utf8mb4`, in place of
    `utf8mb4_unicode_ci`: name one with `?collation=` if your statements compare or sort by it.

  An application Crudifier wrote moves with `cargo bails admin --update`, which writes its manifests too. `sqlx` 0.9.1
  runs no migrations while a `.sql` in `migrations/` is not named as one: move `mark-applied.sql`, which
  `--with-migrations` wrote there, out of it. It is in `migrations/baseline/` now.
- **Security**: the connections to the stores can be encrypted (#1671). `bails-sqlx` and `bails-redis` were built
  without TLS, so PostgreSQL and MySQL were reached in the clear, and a `rediss://` URL, which the documentation named,
  did not connect. Both have a feature `tls` now, off by default. To do, when a store is on another machine: turn it on,
  and use `?sslmode=verify-full`, `?ssl-mode=VERIFY_IDENTITY` or `rediss://`. No default changed, but a SQL store logs a
  warning when its URL chooses no mode of TLS and its host is another machine. Crudifier and the applications it writes
  for PostgreSQL and MySQL have TLS built in, and so use it when the server offers it.
- **Security**: a logout ends the session though another of its requests is still answered (#1660). That request wrote
  the session back as it ended, or renewed it under a new id, so whoever had the cookie stayed signed in. Now it keeps
  nothing of what it did to the session, on any server that shares the store. A login that ends after the logout does
  not carry the session's data to a new id either (#1683), and the same holds for a session whose time runs out during
  a request. To do: a `SessionStore` of your own must write the new `SessionStore::replace`, which has no
  default, so it does not compile without it. One that keeps the sessions on the server writes only while it still has
  the session, in one step; one that wraps another calls its `replace`; one in the browser saves. Its documentation says
  how, and `SessionStoreSuite` checks it.
- **Security**: a page that reads its pushes slower than they come is checked at each heartbeat interval too (#1666). As
  long as something waited for it, the access rule was not asked again, so it kept getting pushes after its right was
  taken away or its session ended. While a check is on its way, what waits stays; a session that is gone gets nothing of
  it.
- **Security**: a second `visible_when` or `enabled_when` on a component, or on an item of Antilia Widgets' menu, no
  longer takes the place of the first (#1718). The first was dropped without a word, so a link with a rule for
  administrators and then one of its own was shown to everyone. Now all of them have to say so; a field with two
  `required_when` is required while either says so. To do: a component whose second rule was meant to replace the first
  needs only the second.
- **Security**: `set_attribute` and `append_attribute` write no URL that runs code (#1673): `javascript:` and
  `vbscript:` where the browser follows or loads a URL, and `data:` in a script or for the page of a frame. Such a URL
  fails the render in development, and is left out with a warning in production. Other URLs are written as before.
- **Crudifier**, security: a user who may not read a table no longer sees what names its rows, such as a customer's
  name, through the references of the tables they may read (#1659): not in the lists, their filters and facets, the
  forms and their search, nor the page of a row's details; they see the key instead. An application generated before
  needs its pages written again: `cargo bails admin --update`, then build and deploy it. Applications that write their
  own pages have `Join::read_when` in `bails-sqlx` and `Lookup::read_when` in `antilia-widgets`.
- **Crudifier**, security: the sign-in page takes five wrong passwords for a name from an address in fifteen minutes,
  and fifty from an address, then refuses more until they end (#1664). Behind a proxy, set the new `BAILS_HOST` and
  `BAILS_PROXIES`, or all its users share one count. `bails::sign_in::SignInLimit::begin` gives a sign-in form of an
  application's own the same limit.
- **Crudifier**, security: that limit counts a client whose address its proxies do not say for certain by the proxy's
  address, as `SignInPanel` does (GHSA-2h7x-f883-qq73); such a client had no limit of its address. To do: an application
  generated before needs `cargo bails admin --update`; a sign-in form of your own that calls `SignInLimit::begin` takes
  the `PeerAddress` when there is no `ClientAddress`, as its documentation shows; and the proxy overwrites
  `X-Forwarded-For` and removes `Forwarded`, or the reverse.
- **Security**: `bails_sqlx::records::Table::unlogged` names the columns whose values the audit log does not keep, such
  as a password's hash (GHSA-cqw2-7583-jqmg): a change of one is logged as `(changed, not kept)`. To do: name yours,
  where your own records are `audited` and write such a column; the log keeps the values it has, until you delete them.
- **Crudifier**, security: the pages it writes no longer show a column that looks like a secret by its name, as
  `password_hash` or `api_key` (GHSA-7f24-mfj5-8f35): not in the lists, their search, sorts, filters, charts, groups and
  exports, nor as what names a row. A form takes a new value for it, and left empty keeps the one the row has, so it
  cannot empty one. The audit log says only that it changed. A table whose key looks like a secret has no pages. It is a
  guess: the generator lists what it hides, and its new option `--show schema.table.column` shows a column that is no
  secret. To do, for an application generated before: `cargo bails admin --update`, with a `--show` for each such
  column, then build and deploy it. `bails_audit` keeps the values written until then: delete its rows that hold
  secrets, and change the secrets that somebody may have seen there or in the lists who should not.
- **Security**: the fields of a form are taken apart only after the request token is checked, so a refused request no
  longer takes some forty times the memory of its body (#1674).
- **The rich text editor deletes no other user's file (#1661).** A user could write the address of another's image or
  file into a text of their own, save it, open it again and take it out, which had the store delete it. A store is now
  asked first, by the new `may_delete` of `RichTextImageStore` and `RichTextAttachmentStore`, for each file of a text
  saved before; only those uploaded since the text was last saved go unasked. **To do:** a store that deletes files
  implements `may_delete`, answering whether the file is the user's of the request; until it does, the files taken out
  of texts saved before are kept.
- **A crafted text no longer holds the server (#1662, #1663, #1675).** Cleaning the HTML of a rich text, highlighting
  its code and reading the addresses of its Markdown take time and memory that grow with the text's length, where a text
  within the editor's limit took seconds, or gigabytes of memory. HTML nested 512 elements deep or more, which was never
  kept, is left out before it is parsed, its words kept.
- **A table of huge spans no longer freezes the rich text editor (#1668).** When the tables of a text ask for over
  50,000 cells more than they have, the editor takes the spans out of those that ask for too many, and keeps only the
  content of a table whose rows still fall too far short of its widest. The server keeps a `colspan` of 1,000 and
  a `rowspan` of 65,534 at most, as HTML does.
- **Security**: visitors who only open pages no longer push out the pages of those at work, nor sign users out, with the
  stores in memory (GHSA-fj24-22m8-vwmr). When `MemoryStore` is full, the pages no event used go first, and in
  `MemorySessionStore` the sessions that hold none of the application's data, as long as they are more than a quarter;
  before, it was whoever had waited longest. To do, for a site anyone can reach: limit the requests of an address in
  front of the application, as [Deploying a first application](docs/deploying.md) shows now, since this makes a flood
  dearer and does not stop one.
- **Security**: on Rocket behind a proxy, a client can no longer choose the address and the host the application takes
  it for (GHSA-rv46-452g-fhhm). Rocket drops a header whose value is not UTF-8, so the proxy's own could be made to
  disappear. Without `X-Forwarded-For` the client's address is not known there now, and without `X-Forwarded-Host` the
  forwarded host is not used. To do, on Rocket: have the proxy set both, and remove `Forwarded`, which alone is not read
  any more. An adapter of your own for a server that drops headers puts the new `bails::https::LossyHeaders` into its
  requests.
- **Security**: a file for the application's `FileParts` is kept only once the page's access rule let the submit in and
  its form was found (GHSA-3w69-m279-f43c). `FileSink::finish` ran before, so a request that was then refused left its
  files. It runs right before the event's handler now, and a sink of a refused submit is dropped unfinished, as one of a
  body that broke off.
- **Security**: `body_idle_timeout` holds for the requests that set the cookies of a WebSocket's answers too
  (GHSA-9hwc-hhrq-xv36), which waited for their body as long as the client liked.
- **Security**: `MarkdownPolicy` finds the addresses of links and images that it missed and a renderer did not
  (GHSA-gg9f-xp72-wwhw), so a `javascript:` link or another site's image could stay in the Markdown of a rich text. To
  do, for Markdown kept before: clean it again as it is shown, or clean the HTML your renderer gives with
  `RichTextPolicy`, which is good to do in any case.

### Breaking changes

- **Breaking: the calls of a handler that name a component take a `Handle` only** (#1784), so one that names it wrong is
  an error of the compiler, not of the event: `cx.add`, `focus`, `remove`, `insert`, `call_on` and `visit_children`,
  their `…_inside`, and `update` and `focus` of `current::target()`. To do, where yours names a path:
  - best, give the component a handle: `const NAME: Handle = Handle::new();`, `.handle(NAME)` on it and `cx.add(&NAME)`;
  - `cx.add_self()`, `cx.add_child("confirm")` or `cx.add_beside("error")` for one near the component whose event runs;
  - `cx.add_page()` for the whole page, in place of `cx.add("")`;
  - where there is only a path, the same call with `_path`: `cx.add_path(path)`, `focus_path`, `remove_path`,
    `insert_path`, `call_on_path`, `visit_children_path`, `update_path`, and `cx.add_path_inside(path, inner)`;
  - `cx.insert(&row, &list, Some(&next))` for `cx.insert_before`, which is gone, as `before` is a handle too, and
    `cx.insert_inside(&list, "rows:12", None, None)` for a new row named by its path.

  An application's Ajax request listener has `add`, `focus` and `remove`, and their `_path`, in the same way. The
  tester, and the widgets' functions such as `dialog.open(cx, &dialog)`, take either, as before.
- **Breaking, for code that names these types or matches on these enums.** Most applications have nothing to do:
  - `LazyPanel<C>` is `LazyPanel<C, R>`, and `FnLens` has a fifth parameter (#1588, #1587). Both have a default, so
    only a function that takes any of them, as `fn themed<C>(panel: LazyPanel<C>)`, has to name it.
    `lazy_panel::themed` of Antilia Widgets has that parameter too, for a call that names its types.
  - `TabsAt`, `DesktopAt`, `CodeEditorAt`, `RichTextEditorAt` and `SplitPanelAt` have no lifetime (#1524, #1533):
    write `TabsAt` for `TabsAt<'_>`. They are no longer `Copy`; their methods borrow them, so one serves for many calls.
  - `Saved` and `Written` have `Refused`, for a write the database refuses (#1531), and `RichTextColor` and
    `RichTextBackground` have `Own` (#1225): a `match` on them needs the new arm.
  - `RichTextColor`, `RichTextBackground`, `RichTextTool`, `RichTextImageType` and `RichTextAttachmentFormat` have
    variants with values (#1225), so `as` no longer makes a number of them.
  - `AjaxResponse` has the field `page` (#1611), and `Piece` of `bails-template` has `LabelName` and `HeadItems`
    (#1583, #1579).
- **Breaking, in tests: `Tester::assert_invisible` fails for a component the page cannot have (#1737).** It passed for
  any path the page shows nothing at, so also for one with a typo, or an id that was renamed, and a test that a button
  is hidden from a visitor then checked nothing. The failure tells the ids there are beside it. A row that is not there,
  a component left out, and one inside a parent that is not rendered are hidden as before. To do: name the right
  component in the tests that fail now. A component that wraps another forwards the new `Component::child_ids`, which
  `Probe` checks; what is inside one that does not give it, or inside a `Box<dyn Component>`, is not checked.
- **Breaking: a step or an action that a widget does not have fails the page (#1732)** where the call was to check, ask
  or refuse something: in `Wizard::validator`, `AntiliaTable::confirm`, `RowActions::hide` and `RowActions::disable`.
  Until now such a validator never ran, the question was never asked and the action stayed allowed on the row, without a
  word. To do: name a step or an action the widget has; the error says which name and at which template.
- **Breaking: `Desktop::panes` and `Theme::custom` take an enum instead of `bool`s (#1733)**, so a call says what it
  asks for. To do: `.panes(false, _)` is `.panes(Panes::Hidden)`, `.panes(true, false)` is `.panes(Panes::Fixed)` and
  `.panes(true, true)`, the default, `.panes(Panes::Editable)`; the last argument of `Theme::custom` is `Shade::Light`
  for `false` and `Shade::Dark` for `true`, in the Rust the theme editor writes too. The state kept of a theme is the
  same.
- **Breaking: a component is found by its handle without the rows of the page's lists (#1747)**: it is looked for from
  the component whose event runs outwards, and a list whose rows are of types that carry no handle
  (`Component::handleless`) builds none of them. So `.handle(…)` gives a component of another type, as `on_remove` does,
  `Decorated<S, C, PRESENCE, true>`. To do, where that does not compile: name that type where a function gives a
  `Decorated` with a handle, and in place of `if own { label.handle(OWN) } else { label }` box both, or end each branch
  with what takes the component. A component of your own that holds others may say `handleless` and `is_handleless`, as
  `loadless`; without them it is walked as before.
- **Breaking: one call opens or closes a window of a `Desktop` in the page's state and in the browser (#1734)**:
  `DesktopAt::activate` and `close` take the `DesktopState` too, so the two no longer disagree when a handler forgets
  one. To do: `DesktopAt::new(&DESKTOP).activate(cx, &mut page.desktop, "help")` takes the place of both lines, and the
  handler's own `page.desktop.activate("help")` goes. `DesktopState::activate` and `close` stay for a page's `init`.
- **Breaking: `Saved::Refused` holds a `Refusal`, why the storage refused a record** (#1762): the kind of `Constraint`
  and the fields it is about, where the CRUD panel says so. A `CrudProvider` that knows neither gives
  `Saved::Refused(Refusal::default())`, which reads as before; `Saved` is `Clone` but no longer `Copy`. `SqlCrud` finds
  the kind, and the fields of the constraints named with `Table::constraint`, which Crudifier writes: an application it
  wrote gets them with `cargo bails admin --update`.

### New, changed and corrected

- **A component of your own that wraps another forwards the new methods**: of `Component`, `for_each_closed_child`
  (#1714), `child_ids`, `handleless` and `is_handleless`, `loadless` and `is_loadless`; of `Field`, `bound_to`; of
  `FormHandler`, `checks_dependents`, `takes_inner_submits` and `limits`. Each has a default, so it compiles without
  them, but what it wraps loses what they tell. `Probe` of `bails-test` finds those a component misses.
- **A form's validator that names the fields it reads runs once those passed** (#1580), whatever the other fields did,
  so one empty field no longer hides its message. `Depending` names them for any validator, `Validator::depends_on`
  for one of your own. **`Equal` names its two fields by itself**, so it shows its error beside those of other fields,
  and is left out when one of its fields is hidden or not on the page. Other validators run as before.
- **Dates take the years 1 to 9999** (#1677): a field took others, which it then could not show in a form it reads
  back.
- **The attributes of the rows and cells of a table refuse what they could not do safely** (#1581): `TagAttributes`
  takes no attribute the component writes itself, and no URL that may be code.
- **An Ajax event of any name the browser has** (#1605), such as `scroll`, `toggle` or `ended`, whether it bubbles or
  not; those a browser sends many times a second are held for 200 ms by default. A name may have dots, colons and
  underscores, as `shown.bs.modal` (#1632). To do: where a script of yours sends an event with `Bails.fire` whose name
  the browser has too, say `AjaxAttributes::fired_by_script`, or it is sent twice.
- **The client waits for the promise that a function called by an answer returns** (#1604): the next call, the updates
  and the next request come once it settles, or after the request's timeout. To do: a function that starts something
  long on purpose returns nothing.
- **Pages take events without a session or a stored state** (#1611): a page that says so with `stateless_events` is
  made again from its URL for each event. Its downloads, the resources of its components and its lazy panels work too
  (#1652).
- **Signing in** (#1593): `SignInPanel` is the whole form around your check of a name and a password, with staying
  signed in and a limit of attempts if asked; `SignOut` is the button that ends the session, and `SignedOutPage` the
  page after it.
- **Forms**:
  - `Constraints` checks the rules of a type that derives the `validator` crate's `Validate`, with the feature
    `validator`, and shows each error at its field (#1587).
  - `Form::body_limit`, `file_limit` and `file_count_limit` are a form's own, larger or smaller than the application's
    (#1584).
  - `Form::takes_inner_submits`: a submit of a form inside it checks and writes the whole (#1609).
  - Text fields of a `bool` and of a `char` (#1585), and `Mask`, as `Mask::new("(###) ###-####")` (#1586).
  - `ChoiceRenderer::with_attributes` and `with_label_attributes` give the attributes of each option and its label
    (#1581), also in Antilia Widgets' `Palette`, `Dropdown` and `MultiDropdown` (#1649).
  - `<bails:label>` inside a label marks the text that names the field in its messages (#1583).
  - `FeedbackPanel::with_items`, `list_class` and `item_class` change the markup and the classes of the messages
    (#1582).
  - `AjaxAttributes::element_fields` sends the fields inside an element with its event, without a form (#1595).
- **Lazy panels wait until their content is ready** (#1588): `LazyPanel::ready_when` says whether it is, and one
  request asks for all the waiting panels of the page. `on_content_loaded` hears that it came.
- **The application hears the pages' connections open and end** (#1596), with `AppBuilder::connection_listener`, and
  `Pusher::connections` and `connection_count` tell who is connected.
- **Pages, their heads and their markup**:
  - `DataPage::policy` adds sources to the Content Security Policy for one page, and says who may frame it (#1592).
  - `<bails:head-items/>` says where a template has its head items, or a named place for some of them (#1579); `needs`
    of an `Asset` or a `HeadItem` names what is written before it (#1578).
  - An Ajax answer changes a `<meta>` of the page and swaps a style sheet named with `HeadItem::named` (#1606).
  - Templates of XML, such as a feed or a site map, and resources that answer with them (#1591).
  - A resource that says the hash of its content, with `Resource::content_hash`, has it in its URL, and browsers keep
    it for a year (#1576).
  - `Transformed` rewrites the markup its body rendered (#1590), and `AppBuilder::configure_listener` hides or
    disables any component of the application (#1589).
  - `col_attributes` gives the attributes of a table column's `<col>` (#1597).
- **Components near the one whose event runs** (#1748): `cx.add_child("confirm")`, `cx.add_beside("error")` and
  `cx.around("form")` name its child, one beside it, and the one around it whose child `form` it is in, as a part of a
  widget reaches the widget; `ComponentPath::around` gives the last of a path.
- **The client**: a page's scripts hear that an Ajax call waits, on `/ajax/call/queued`, or never goes, on
  `/ajax/call/dropped` with the reason (#1608); a call whose element left the page while it waited is not sent
  (#1607); and a script that the network lost is asked for again (#1713).
- **`bails-test`**: `Tester::session` and `change_session` read and change the session's data, also before a page
  starts (#1610). `Tester::state`, `assert_component` and `component_tree` give the page's state, the type of a
  component and the tree of them all (#1599).
- `bails-macros` compiles in an application that does not happen to turn on the feature `clone-impls` of `syn`
  (#1587).
- A handler that updates a closed dialog and, by its handle, a component inside it no longer fails (#1714).
- **Antilia Widgets**, new:
  - the rich text editor takes colors, picture types and file formats of the application's own (#1225);
  - `infinite_list::remove_entry` takes one entry out, and a push those whose rows are gone (#1523);
  - `DesktopState::close` and `DesktopAt::close` close a window from a handler (#1526);
  - a wizard's own button keeps the step's input with `keep_input`, or takes one field of it with `take_input`
    (#1527);
  - `Breadcrumb::structured_data` writes the trail for search engines, as a `BreadcrumbList` of schema.org (#1530);
  - `Range` takes a `DateTime<Utc>`, and a `ZonedDatePicker` writes its bounds and tells its errors on its zone's
    clock (#1543, #1552);
  - the date and time pickers, the search box, the code editor and the box of the chips follow their validators: they
    offer what is allowed and stop at the longest text (#1521, #1522, #1551).
- **Antilia Widgets**, corrected:
  - in the dialog of a CRUD panel, the hooks, behaviors, visibility and handlers of the fields take effect (#1520,
    #1534);
  - a wizard's Previous and First keep no password, nor input longer than its field takes (#1542);
  - the wizard and the desktop ask `configure` of their steps and windows (#1622);
  - the panel of a closed tab leaves the page, without a placeholder in its place (#1525);
  - notifications work on a page that has no state (#1529);
  - a file attached to a Markdown text is a file again as the text loads (#1229);
  - a column dragged by its header moves under a copy of the header, not the browser's box of a link (#1559).
- **Names a typo cannot get into** (#1708), all optional; text is still taken everywhere, though deprecated for topics
  (#1721). `bails::dom` has the DOM's events, `.on(dom::CLICK, …)`. `push::TopicOf<T>` is a topic with the type of its
  data, one constant for `Push::fire_of` and for the new `ComponentExt::on_topic`. `text_key!("count")` is a text's key
  that `Texts::check` looks for, as it does for the templates'. `antilia-widgets` exports the events `ACTION_EVENT` and
  `CHOOSE_EVENT` of `autocomplete`, and `FAILED_EVENT` and `CANCELED_EVENT` of `upload`.
- **Topics of pushes are typed, and their names as text deprecated** (#1721). The methods that take a topic as text
  still work as before, with a warning as the application compiles that says what to write in their place. To move,
  declare each topic once, with the type of its data, `const NOTES: TopicOf<Note> = TopicOf::new("notes")`, a
  `TopicOf<()>` when it brings none, and rename: `on_push("notes", |state, cx, data| …)` to `on_topic(NOTES, |state, cx,
  note| …)`, whose handler gets a `Note` rather than a `&Value`; `subscribe("notes")` to `subscribe_to(NOTES)`;
  `Push::fire("notes", json!(…))` to `fire_of(NOTES, &note)?`; and `Audience::topic("notes")` to `NOTES`, or
  `Audience::from(NOTES)`. In `antilia-widgets`, a table's `pushed_rows` and an infinite list's `pushed` to
  `rows_topic(ROWS)`, and `RowsPush::fire` to `fire_of(ROWS)`, of a `TopicOf<RowsPush>`. A name known only at run time
  goes into the same methods, as `Topic::parse(name)?`. The type has to fit what is already pushed: data that is not of
  it is a bad request, and the handler does not run, so a `TopicOf<()>` takes `null` and not `{}`.
- **A name that a widget does not have is logged as a warning (#1707)**, once: of a step, a tab, a window or a column
  that a call such as `Wizard::show_when` or `AntiliaTable::component_cells` gives. The page shows as before; the call
  still does nothing.
- **A page left with several editors changed keeps the text of each (#1704).** What each sends as the page is left ran
  at the same time over the same version of the page, so a reload could show all but one of them without the last
  typing. Such events now run one after the other.
- **A page loaded again right after typing shows the last of it, also when it reaches the server before the text does
  (#1704).** The client names what it sent as the page is left in the cookie `bails-leaving`, for ten seconds, and the
  server waits for it, up to a second. The cookie holds random ids alone.
- The guide reads as one site, with a search: `docs/` is an mdBook, with a start page by where the reader comes from
  (#33). New pages: forms and validation, sessions and signing in, and deploying a first application.
- **An Ajax event loads less** (#1655): `DataPage::load_for_event` says what a page needs before an event's handler, and
  `TableRows::load_for_event` answers it for a data table, so a sort or a search reads the rows once. Components that
  load nothing are no longer walked for loaders.
- **A list of widgets builds no rows to find a handle** (#1757): the components of `antilia-widgets` say `handleless` as
  Bails' own do, a wrapper or a container as what it holds, and an `AntiliaTable` as the types of its component cells.
- **`FileBacking` costs far less** (#1679): it keeps the versions of a page in one file, not one file each, so small
  pages take about a tenth of the CPU for a write, and a third of the disk. It writes the files of an older version anew
  when it opens; going back to 0.1.0 does not find the pages written since. `Queued` no longer writes a version
  forgotten while it waited.
- `bails-convert`: the command `cargo bails-convert templates` converts the HTML templates of a Wicket application, and
  lists what is left to do by hand (#35). `docs/converting-an-application.md` converts a small application with it, step
  by step.
- `bails-convert`: the command `cargo bails-convert texts` converts the `.properties` files of a Wicket application to
  Fluent's, named after their templates, with the keys Bails gives the messages of validators, and lists what is left to
  do by hand (#35).
- `bails-convert`: the command `cargo bails-convert pages` writes a skeleton of each page and panel of a Wicket
  application from its template and its Java class: the struct, the parameters, the state and a component for each id,
  with a `todo!()` that names the Java method in the place of its logic (#35). It keeps a password out of the stored
  state, writes `optional()` for one that is not required, and says which validator an `EmailTextField` and a
  `UrlTextField` have by themselves. A panel that extends another has one too when its `<wicket:extend>` is inside a
  `<wicket:panel>`, and a layout with its `<wicket:child/>` inside an element with an id, which has none, is told what
  to change.
- The example `moved` (#35): a Wicket application of our own, what `cargo bails-convert` wrote of it, and the Bails
  application it became, with the same tests; the guide says what that took and what the skeletons leave open.
- The showcase's page of panels has a `Border`: a titled box around markup of the page, which its title folds (#1754).
- **Crudifier** reads MySQL and MariaDB (#1253) and SQLite (#1252) besides PostgreSQL. An edit leaves the values a form
  cannot show as they are: MySQL's zero dates, its times beyond a day and the empty value of an enum (#1532, #1544); and
  SQLite's that are not of their column's type show as they are stored (#1568).
- **Antilia Widgets**: `Reading::load_for_event`, `CrudState::rows_for_event` and `tree_grid::needs_nodes` answer
  `load_for_event` for a table, a CRUD panel and a tree grid; `PageContext::event` tells it the event (#1678).
  `CrudState::rows_for_event_with` does so for a panel whose rows the page reads with a `Reading` of its own (#1728).
- **Crudifier**: a sort, a search or another page of a generated page reads its rows once (#1696). An application
  generated before needs its pages written again: `cargo bails admin --update`.
- **Crudifier**: every generated list exports the rows its search and filters keep, as CSV and Excel (#1761).
- An application that announces its Ajax answers loads a page's data once for an event that `load_for_event` answers, as
  the others do, unless a listener changes the state or the session, or the application has a request listener (#1697).
- **Antilia Widgets**: `TabsAt`, `DesktopAt`, `CodeEditorAt`, `RichTextEditorAt` and `SplitPanelAt` take a `Handle`
  (#1524, #1533); the CRUD dialog keeps open and says so when the database refuses a write (#1531); the notifications
  show the feedback of every Ajax answer by themselves (#1528); the rich text editor takes features of the page's own,
  with menus and tools (#1228).
- The browser's offset from UTC, as `ClientInfo` gives it, is within eighteen hours for `-32768` too, which passed the
  limit, or panicked in a debug build (#1672).
- The showcase's page of links opens a popup window, closes it by its own link and counts its closings (#1755).
- **A `cargo bails` from crates.io writes applications that take Bails from there too, at its own version** (#1778), the
  new `Source::Release`, in place of the last commit of the repository, which may stop them from building. `--update`
  moves them to the version of the `cargo bails` that runs it. `--bails-git`, `--bails-rev` and `--bails-path` do as
  before, and so does a `cargo bails` installed from the repository. `Source::default()` follows the same rule. An
  application written before stays on the repository: to move it, write `"bails": "Release"` in place of the `bails` of
  its `.bails-admin/options.json`, then run `cargo bails admin --update`.
- **The generated forms check what their columns take (#1763).** Crudifier writes validators from the length of
  `varchar(n)` and `char(n)`, the digits of `numeric(p, s)`, and the CHECK constraints of one column that compare it
  with a constant, a range or a list of values, those of a PostgreSQL domain too. Any other check is left to the
  database, and the generator's report names it. MySQL's checks that are `NOT ENFORCED` are not read. In `bails::form`,
  new validators `OneOf`, of a list of values, and `Digits`, of a decimal's, and `Range::more_than` and
  `Range::less_than`, whose bound is refused; their messages are `not-one-of` and `too-many-digits`, which an
  application that writes every message itself has to add. `cargo bails admin --update` gives an application written
  before its validators. The list of a text ignores case on MySQL, MariaDB and SQLite, whose columns may (#1807); on
  MySQL and MariaDB the form still refuses a text that differs from the list's by an accent alone, which their default
  collations take.
- **The generated application shows the values whose type has no field (#1764).** Arrays, ranges and the other types a
  database writes as text are read as their first 500 characters, and the binary ones as their size, in the list and in
  the dialog, and never written; a `tsvector` stays out. A table with such a column that must have a value, and has no
  default, offers no «New», nor a `create` tool of the MCP server, and the generator's report says why. In `bails-sqlx`,
  `Table::shown` reads a column so, as `ShownAs` says.
- **Every text of a generated application is in a file to translate (#1765).** The texts of each table's page are in
  `texts/{de,es,fr}/<table>.ftl` too, copies of the English ones, and the captions of the menu and the home page in
  `texts/<language>/menu.ftl`: `MENU` holds their keys. A page says the comment of its table under its title, and its
  form that of each column under its field, the first 300 characters. `cargo bails admin --update` adds the files, and
  merges what a new column adds with what was translated.
- **The lists of a generated application have saved views (#1766).** A user saves how a list is searched, filtered and
  sorted, and its columns, under a name, for themselves or shared with whoever may read the table: `Crud::views`, kept
  by `SqlViewStore` in the table `bails_view`, which the application creates when it starts, and which the generator and
  the drift check leave out as they do `bails_audit`. `cargo bails admin --no-views` writes an application without them;
  `--update` adds them to one written before, or takes them out with `--no-views`. `bails_sqlx::views::saved_view_table`
  creates its table unless it is there. In `antilia-widgets`, a view another user shares names the row a filter refers
  to by its key, not by the label its owner saw.
- **A generated application starts for a user of the database who may not create tables (#1793)**, once its own two,
  `bails_audit` and `bails_view`, are there. It created them with `CREATE TABLE IF NOT EXISTS`, which PostgreSQL, MySQL
  and MariaDB refuse to such a user even when the table is there. When one is missing, the error names it.
  `cargo bails admin --update` gives it to an application written before. In `bails-sqlx`, `records::create_audit_log`
  and `views::create_saved_views` do it.
- **The lists of a generated application have a chart and groups (#1767).** One whose table or view has a column of few
  values (an enum, a reference, yes or no, a text) or of dates has the tabs Chart and Groups, with the count of each
  group's rows and the sum and the average of their amounts: its numbers but keys, references, those that look like
  secrets and those that name or date, as a number, a rank or a year. The rows of a reference's group are named only to
  who may read its table. In `bails-sqlx`, `SqlList` groups its rows too. In `antilia-widgets`,
  `CrudState::detail_groups` reads the groups of a detail panel; a click on a bar chooses its value among the panel's
  facets, which undid it before when they were sent; and the groups of a yes-or-no column show «Yes» and «No».
- **The showcase shows `TimeField` and `ZonedDatePicker`** (#1782), on its page of the date and time pickers: a time of
  day alone, and a moment on the clock of the time zone chosen.
- **The code editor's errors stay as they are during a press (#1798).** They went, or came, as the press of a button
  took the focus from the editor, which moved the page under the pointer, so the press could miss its button. They are
  now shown once it ends.
- **The lists of a generated application are faster on tables of millions of rows.** `cargo update` gives it to an
  application written before, with nothing to write again.
  - The name of a referenced row is read for the rows of the page alone, not for each row that the page skips, a sort
    compares or a group counts; a sort by it joins the other table (#1802).
  - On PostgreSQL, a search that few rows meet finds them first and sorts them after (#1803). The guide of Crudifier
    says which index a search can use.
  - The facets that count the same filtered rows read them once, in one query, on PostgreSQL and SQLite (#1804).
    `Faceted::facets_at_once` does it, which a provider of your own may leave out.
  - A list of a view numbers the rows of the page alone, unless it is filtered or sorted (#1805).
  - The tabs of a panel's chart and groups, and the choice of what they group by, no longer read the former rows and
    groups first (#1806).

## 0.1.0 (2026-12-23)

The first release of Bails, a server-side component framework for Rust built on the ideas of Apache Wicket: plain HTML
templates checked at compile time, pages that keep a small state between requests without holding a socket, forms
that convert and validate, Ajax that re-renders single components over plain HTTP, a headless tester, and no inline
JavaScript. Rust 1.88 or later (edition 2024). Licensed under the Apache License, Version 2.0, as Advanced Widgets is (#248).

### Crates

- `bails`: components, pages, state, forms, texts, sessions, resources, push, the data table.
- `bails-template`: the reader of templates and of the layouts they extend, which `bails-macros` uses at compile
  time and `bails` in development (#255).
- `bails-macros`: `#[template]`, `asset!` and `lens!`.
- `bails-axum`: mounts an application in Axum.
- `bails-test`: the headless tester, and the test suite every state store passes.
- `bails-sqlx`: page states and sessions in SQLite, PostgreSQL, MySQL or MariaDB, and an application's records in a
  table of SQLite or PostgreSQL (#155).
- `bails-redis`: page states and sessions in Redis, and the bus that carries pushes between servers.
- `bails-actix`, `bails-poem`, `bails-rocket` and `bails-salvo`: mount an application in actix-web (#679), Poem (#680),
  Rocket (#682) and Salvo (#681). `bails-actix` needs Rust 1.89 and `bails-rocket` 1.95.
- `bails-crudifier`: writes the admin application of a PostgreSQL database, `cargo bails admin` (#864).
- `antilia-widgets`, Antilia Widgets for Rust: the components of Advanced Widgets, on top of Bails (#225). It was
  `bails-widgets` until 0.1: depend on `antilia-widgets` and `use antilia_widgets::…` in its place. The core crates
  above never depend on it nor name it, which CI checks (`scripts/check-layers.sh`).

### What is in it

- **Templates** (#2, #36): plain HTML with `bails:id`, `<bails:panel>`, `<bails:container>` and `<bails:message>`,
  read when the crate compiles; a page's template extends layouts (`<bails:extend>`, `<bails:child/>`) and adds to the
  head (`<bails:head>`). A template and its code that disagree do not compile. Fragments (#157): markup a
  `<bails:fragment name="…">` marks is rendered not where it is written but by the struct `#[template]` writes for it,
  a component the code puts in a slot, one fragment or another as the state says, in a `Box<dyn Component<S>>`, which
  is the component it holds; its texts and head are the template's, its paths, events and Ajax updates a panel's.
  Enclosures (#158): markup around a component, `<bails:enclosure child="…">` or `bails:enclosure="…"` on an element,
  rendered only while the component is visible, which is asked once; its ids belong to the level around it. An Ajax
  update of the child alone shows or hides it: the attribute form's element carries an id (`<markup id>~enclosure`)
  and a placeholder while hidden; the element form updates the closest component around it, or at the page's level
  renders the page anew (an error in development). Events, resources, form fields and announcements of a component in
  a hidden enclosure are refused. A child that is not inside it does not compile.
- **Components** (#3, #31): labels, containers, links, `ListView`, `RepeatingView`, panels; visibility, enabling,
  placeholders and attributes on any component; the scripts and style sheets a component needs in the page's head
  (#60), and assets served at hashed URLs (#61). A list or a data table finds an event's row by the text its key shows
  as, without formatting the keys (#237, #294): integer keys are compared as numbers with the segment, read once and
  only as an integer writes it (no `+`, no leading zero, no `-0`), and `String` or `&str` keys as text.
- **Handles** (#1373): `component.handle(handle)` names a component by a `Handle` rather than its path, and
  `cx.add(&handle)` and `cx.focus(&handle)` find it wherever it is, the one nearest to the component whose event runs;
  `cx.add_self()` adds that component itself. The partial page answer code without a context reaches
  (`current::target()`), the application's Ajax listeners, the places `cx.insert` and `cx.insert_before` put a new
  component in, and announcements, to `Reach::Handle` and `Reach::WithinHandle`, take one too (#1374). So do the
  forms: `Form::default_button`, `Button::submits`, `submit_form_on`, `FeedbackPanel::of` and `within`, and the errors
  of a form's validators, `ValidationError::at` and `with_label` and the fields `Equal` compares (#1375). A component
  that wraps a button of a form forwards `Submitter::form_handle`, which the tester's `Probe` checks. So do
  `Download::resource`, whose resource's name can be a `ResourceName` declared once, and every step and assertion of
  the tester, `tester.click(&SAVE)` (#1376); the indicator, the veils and the throttle's id of `AjaxAttributes`; and
  the functions of `antilia-widgets` that name a component: `open` and `close` of dialogs and popovers, what a popover
  points at, `reload`, `row_again`, `rows_again`, `update_node` and `repaint_entry` of tables, trees and lists,
  `scroll`, the uploads', the feedback a `Notifications` shows or leaves out, `notify_in`,
  `MarkdownPreview::following` and the target of `ThemeChoice` and `LookChoice` (#1377). `cx.add_inside`, `cx.call_on`
  and `cx.call_on_inside` add a component inside another and call a function of the page's script with the id of a
  component's element; `RenderContext::path_of`, `path_near`, `id_of` and `element_id` find them while a component
  renders. Paths and ids work everywhere as before.
- **Component visitor** (#1378): `cx.visit_children(&handle, |found, visit| …)` visits the components below one, as
  Wicket's `visitChildren`, once the handler is done: the visitor tells them by type (`found.is::<AddressPanel>()`), by
  handle or as the fields of a form, whether the page shows them and they take events, and adds, focuses or calls a
  function for those it wants (`visit.add()`), skips what one holds or stops. `bails::visit_children` visits at once
  what is below a component at hand, as in a test. The parameters of the structs `#[template]` writes default to `()`,
  so they are named without them, but for those of a template whose layout has components.
- **Values given to the components inside** (#287): `Component::provide` gives values, each of a type of its own, to
  the component and to every component inside it, and `RenderContext::given::<T>()` reads the nearest one while a
  component renders: a value given nearer hides one given farther out, and a sibling's or a cousin's values are never
  seen. An Ajax update renders a component as its page does: on the way down to it, each component around it is asked
  once, from the root down. `provide` must be pure, from the state alone; the values live for one render and are never
  stored, and a page whose components give nothing allocates nothing for them. Components that wrap another forward
  it, as `Decorated` does.
- **A component's path where it is asked for its children** (#818): `bails::configure::path_of(markup)` gives the
  path of the component the framework asks in `Component::child` and `Component::for_each_child`, on every walk it
  makes (renders, events, resources, forms, Ajax updates, announcements, loads, hooks), so a widget reads its children's
  configure answers there with `bails::configure::of`, at the paths they have below it. The tabs so choose a panel
  updated alone as they choose it when they render: the first tab their panels' configure steps show, when the state
  names none.
- **Values given to the handlers inside** (#230): `EventContext::given::<T>()` and `ResourceContext::given::<T>()` read
  what the components around a handler's component give, and the component itself, as `RenderContext::given` does:
  the dispatch asks each component on its way down, once, from the root down, and never one the request may not reach.
  A handler reads the values given as the event came; the components it adds render with what is given from the state
  it left. A form's button, and a form inside the submitted one, read what is given around them as the submit came,
  before the fields took their input; a listener of an announcement, what is given around it as it hears.
- **Models and lenses** (#4): closures as models, and `lens!(Order => lines[key].quantity)` into the state, checked
  by the compiler.
- **Pages and state** (#5, #6, #15, #29): typed URL parameters; a `serde` state for each version of a page, stored in
  memory, sealed into the page, in a SQL database or in Redis; `DataPage` for data loaded for each request and never
  stored; post/redirect/get; expired and error pages. A page, a handler, a listener or a resource that panics is
  answered with the error page, by Ajax with an error the client reports, and over a socket with a failed call, and
  is logged once (#156). Each render's events count once (#176): the state token a page's events bring carries the
  render's id, signed for the session, which the server spends before the handler runs, so a double submit, a link
  followed twice or an Ajax event sent again runs no handler and goes where the first went (or, after
  `AppBuilder::stale_wait`, 10 seconds by default, to a copy of the page with a warning), and the versions that two
  tabs or the back button make never overwrite each other. The stores in memory, in a SQL database and in Redis spend a
  render with `StateStore::spend`: in one atomic step, it marks the render spent and gives the number of the version
  its event makes, higher than every one of the page's; for other stores, as the sealed one, each server keeps the
  spent renders in its memory, or, with `AppBuilder::spent_set`, all the servers keep them in a `SpentSet` they share
  (#198), Redis's (`RedisStore::spent_set`) or a SQL database's (`DatabaseStore::spent_set`, in the table
  `bails_spent`): a render's mark and the note of what its first event made, both derived and sealed with the
  application's secret, so the set gets no session, page or state, and a double submit whose requests reach two
  servers without sticky sessions runs once; `bails_test::stores::SpentSetSuite` checks a set, with two applications
  on it as two servers. A store keeps a version its render's event left as it was with `StateStore::keep` (#218): for a
  time to live from then on, as its page's newest and its page as its session's newest, as a save would, and, in a store
  that spends renders, with the render noted as having kept it, so the render's later spends find that version; the
  number the render took is never given again. The stores in memory, sealed in the page (while its token is fresh), in a
  SQL database, in Redis and the cache in front of one keep them; a store that keeps none, as by default, makes the
  application save a new version. An event whose handler left the page's state as it was and told nothing, on a page
  that shows no message, saves no version: the application has the store keep the one it came from, and answers with its
  token and a new render, so a page whose timer ticks on a state that does not change neither fills the store nor sees
  its version expire; a login, a logout, a change of the language or a handler that sends the browser elsewhere saves
  one as before. A render's id carries when it was made, 44 bits of milliseconds and 20 random bits, which a server
  draws again when another render it made in the same millisecond has them (#388), under the same signature; the
  application refuses as expired a render made further than the state's time to live from now, and the
  memory and Redis stores, and the application's own memory of spent renders, refuse one they do not remember made no
  later than the newest one of its page they forgot for their number, and the application's memory, of a page of its
  session it forgot, or, past 10 000 sessions forgotten whole, of any: so a render never runs twice, however long its
  version is kept; the servers' clocks are kept in step. `bails_test::stores::StoreSuite` checks both: `kept_versions`,
  for a store that says it `keeps_versions`, and `forgotten_renders`. `bails-axum` runs each event on a task of its own,
  so an event whose browser stops waiting runs to its end once its render is spent, up to `AppBuilder::detached_events`
  at once, 256 by default.
  A page a second tab shows, a duplicated tab or a `?s=` URL opened in a new tab while its tab is open, goes to the
  home page before it sends any event (#180): the client keeps the tab's id and the instances it opened in its
  `sessionStorage` and asks the other tabs on a `BroadcastChannel`, from a public id of the instance the page carries;
  a reload, the back button and a fresh visit stay. `AppBuilder::duplicate_tabs` and `duplicate_tabs_of` choose the home
  page (`DuplicateTabs::Home`, the default), a fresh visit of the page (`Recreate`) or both tabs on one instance
  (`Allow`), and the topic `/tab/duplicate` lets a page show a message in place of leaving.
- **The memory store in parts** (#843): a `MemoryStore` of at least 512 pages, as the default's 10,000, splits its
  sessions into parts by a hash of their ids, up to 4 for each CPU and of at least 256 pages each, each with a lock of
  its own and its share of `MemoryStoreLimits::pages`. An event takes its store's lock three times, to load, spend and
  save; with one lock, on 8 cores, half the takes found it held (#821). A session's pages are all in one part, so the
  limits of a session and of a tab hold exactly; the limit of all pages holds within each part, whose least recently
  used pages go first.
- **Presence hooks paid for where they are heard** (#842): an event walks the page's tree for the components that hear
  their presence (`ComponentExt::on_initialize`, `on_remove`, `on_readded`, `Component::presence`) and their rows'
  once before it and once after it, and a page made once. The walks skip a component that says neither it nor one
  below it hears (`Component::is_deaf`), and a list whose rows' type says none of its values ever does
  (`Component::deaf`) builds none of its rows for them: Bails' labels, links and fields, the structs of `#[template]`,
  containers, lists, forms and data views that hold only such, and a `Decorated` without presence hooks are deaf; a
  component of a type of one's own is walked unless its type says so. A click on a row of a page of 2,000 rows takes
  0.57 ms of CPU, against 3.20 ms when each event walked the tree four times.
- **Ajax** (#10, #18, #152): handlers name the components to re-render; behaviors on any event; calls of the page's
  own scripts; the application's listeners of every Ajax answer; a small client with a request queue, DOM morphing
  that keeps focus and input (`docs/updates.md` says what an update keeps and what it does not, compared with
  Wicket's replacement, #840), and a veil, which publishes the moments of every call, the elements an update adds and
  takes out, and the page's connection as topics with Wicket's names (`Bails.Event.subscribe`), and runs the Ajax call
  listeners an element names (`.ajax_call_listener(…)`, `Bails.ajaxCallListener`). Links and forms work without it
  (#131); a link's URL is written once, in its `href`, from which the client takes its event's (#140). A page writes a
  component's markup id only where it is needed: on forms and fields, placeholders, `FeedbackPanel`s, data tables and
  the components that render themselves again, and on those declared with `.with_markup_id()`, as Wicket's
  `setOutputMarkupId(true)`; an update or a focus of a component without one is an error in development, and updates the
  component around it in production (#140). The attributes of an element's Ajax calls, as Wicket's
  `AjaxRequestAttributes` (#186): channels that queue, drop or keep to the active call, all in the page's one queue;
  throttles and debounces; the browser's default action prevented; propagation to the elements around; a timeout per
  call; a child selector, whose child's id the handler reads (`cx.child()`); extra parameters (`.param`) and dynamic
  ones, from functions the page's script registers (`.dynamic_params`, `Bails.parameters`), read typed by the handler
  (`cx.param::<T>`), whose bad value fails the call with a 400 (`cx.fail`); a busy indicator per component in place of
  the veil (`.indicator`), shown by the `workshop` example; timers (`.on_timer(Timer::every(…).when(…), …)`,
  `.self_updating(…)`), one tick at a time, without the veil, waiting while the page is hidden, as the `workshop`
  example's clock; what the browser tells of itself, its time zone, languages, screen and window, sent once the page
  shows an element that asks (`.on_client_info`) and kept in the session, typed and bounded (`cx.client_info()`); calls
  of the page's functions made before an answer's updates (`cx.prepend_call`), as Wicket's `prependJavaScript`; set per
  component (`.ajax_attributes("input", …)`) and for the whole application
  (`AjaxRequestListener::update_ajax_attributes`); behaviors of several events (`.on("click keyup", …)`), and the
  mouse's, the context menu's, the clipboard's, `reset`, `focus` and `blur` heard. A press on a veil leaves the focus in
  the field the user types in (#1259).
- **A notice when JavaScript is off** (#835): every page starts its `<body>` with a `<noscript>` that says JavaScript
  is off and parts of the page may not work, as a link loses what a form holds and was not posted, and a field that
  sends itself on `change` cannot be sent. Its text, `bails-noscript`, is Bails' own in English, German, Spanish and
  French, which the application's texts override; a `<p class="bails-noscript" role="alert">`, with no inline script
  or style. `AppBuilder::noscript_notice(false)` turns it off, for an application built on page loads alone.
- **Announcements** (#185): a handler announces a payload of a type of the application's to the whole page, the
  components around it, those inside it or inside another one, or one component (`cx.announce`, `cx.announce_to`,
  `Reach`), and the components that listen for that type (`ComponentExt::on_announce`, `Component::on_announcement`),
  the page's root and the application (`AppBuilder::on_announce`) hear it in the same request, in a fixed order, and
  change the state and update themselves. Hidden and disabled components hear nothing; listeners that announce again
  are held to 8 deep and 64 announcements an event. The CRUD panel announces what it wrote, `crud::Changed`, which
  the crud example's line above the panel counts.
- **Every Ajax answer announced** (#1404): with `AppBuilder::announce_ajax_answers(true)`, Bails announces an
  `AjaxAnswer` to the page as each Ajax answer that updates components is made, as Wicket broadcasts its
  `AjaxRequestTarget`, so a feedback panel or a cart's count adds itself to every such answer,
  `.on_announce(|_: &AjaxAnswer, _, cx| cx.add_self())`. Not for an answer that loads the page or leaves it; off by
  default, so that an Ajax request walks no page to find its listeners.
- **Ajax answer** (#770): its `calls` are now `append`, the pair of `prepend`; the JSON key changed, with no alias.
- **Forms** (#9): conversion, validation, form validators, several buttons, feedback per field, refused input shown
  again; fields that update by Ajax (#64), as the user changes them (`.on_change`), and forms that check their input
  as the user types, taking none of it (`Form::validating`) (#186); groups of radio buttons and of check boxes
  (`RadioChoice`, `CheckBoxMultipleChoice`), whose Ajax event brings the group's every checked box (#211); forms
  inside forms (#142); file fields of one file or several, whose
  limits and kinds are checked as their bytes come and whose files live for their request unless a handler keeps
  them, and a bar of how much of a form's files went while an Ajax submit sends them, which the page's scripts hear
  as `/ajax/call/progress` (#177); files, sent in pieces that pause and resume (#66, #124).
- **Data** (#32, #62, #135, #151, #155): data providers that read a page of rows, sorted and filtered; a data table
  rendered on the server, with sorting, paging and filters. The tables sort only by their columns' keys, never by one
  the browser made up. Records that are also inserted, updated and deleted, at the version they were read at and
  within what the user may see, records in memory for tests, and `InRequest`, which finds the records of each request
  in its extensions.
- **Sort links** (#1388): `table::SortLink` sorts the rows of a `TableState` by a key in the page's own markup, a list
  of cards as well as a table, and updates the component around it, as Wicket's `OrderByLink`; `table::SortHeader` is
  the `<th>` around one, with its `aria-sort`, as `OrderByBorder`. An application that writes the table's texts in a
  language of its own adds `table-sorted-ascending` and `table-sorted-descending`.
- **Choice filter** (#1390): `table::ChoiceFilter`, a drop-down in the filter row of a `DataTable`, of an optional
  choice's choices or of yes or no, as Wicket's `ChoiceFilter`. It applies the filters from the first page as the user
  chooses, and without JavaScript with the row's button. Its empty option says `table-all` and its name is the
  column's header, unless the application says others; `table-yes` and `table-no` are the other new texts.
- **Sessions** (#28): a typed session in memory, in a sealed cookie, in a SQL database or in Redis, renewed at login,
  ended at logout and after its timeouts.
- **Cookies** (#239): an event's handler, a page's `init` or `load` and a resource set a cookie on their answer with
  `set_cookie(Cookie::new(name, value))`, remove one with `remove_cookie`, and read one with `cookie(name)`. A cookie
  is `HttpOnly`, `SameSite=Lax`, `Secure` and `Path=/` unless the application loosens one of them, and always `Secure`
  over HTTPS. Its domain is one the application named with `AppBuilder::cookie_domain`, written only for the hosts
  under it. Bails' own names are refused, and so are names and values outside RFC 6265, the `__Host-` and `__Secure-`
  rules broken, and more than 16 cookies an answer. The cookies reach a page, an Ajax answer, a redirect, a resource
  and a download, and over the socket the client's cookie path; a request that fails sets none. The tester's
  `take_set_cookies` gives the `Set-Cookie` headers its answers carried.
- **The current request** (#187): code without a context reads the request it runs in, as Wicket's
  `RequestCycle.get()`, `Session.get()` and `Application.get()`: the page, route, component and event it reached, its
  language, its session data, the application's texts and values, and its headers but those that carry credentials;
  read only, `None` outside a request, carried by the request's future and into a spawned task only with
  `current::scope`.
- **Request listeners** (#181): `RequestListener`s around every request, as Wicket's `IRequestCycleListener` and
  `IExceptionMapper`: `begun`, which adds to the request's extensions and spans and may refuse it, `resolved`,
  `completing`, run before anything of the request is written, whose error keeps nothing of it, `failed`,
  `map_failure`, which answers a failure with a redirect or an answer of the application's, never with its details in
  production, and `ended`, with the status, the time and the outcome; and `UrlListener`s, which map the query of the
  URLs of pages and resources before anything is signed onto them.
- **Strict session ids** (#236): the session id's cookie is `<id>.<k|n>.<mac>`, signed with the application's
  secret, saying whether the store keeps a record of the session. A request takes the id only when the application
  signed it and the store keeps a record that lives, or kept none, as the cookie says; otherwise it gets a new id, and
  the states of the old id's pages go: a cookie the application did not sign, and one whose session expired, was taken
  or evicted, or no longer reads, so an expired id is never used again. A record once kept stays, empty if nothing is
  left in it, until a logout or its timeouts. In production the cookies are `__Host-bails-session` and
  `__Host-bails-session-data`, and one of the bare name is ignored. `AppBuilder::previous_secrets` keeps taking the
  cookies of a secret used before, and signs them again. `SessionId::from_cookies` and `SessionId::set_cookie` are
  gone, `Tester::session_id` reads the id, and `bails-test`'s `SessionIdSuite` checks all this with a store on the
  server, which the memory, SQL and Redis stores pass. The cookie's form changed, so sessions made before start anew.
- **Formats of what is stored** (#233): a session's record and each version of a page's state start with the number
  of their format, one byte, within what is signed or encrypted when the store keeps them in the browser, so servers
  of two versions share a store in a rolling deploy. A server reads every format up to its own, a record of an older
  one with the defaults of what came after it, written again at once in the format it writes; it leaves a record of
  a newer format alone, neither read, written, taken nor renewed, gives the request a new session and logs a warning
  once; and a version of a page's state of a newer format has expired for it. `AppBuilder::session_format` and
  `AppBuilder::page_state_format` pin the formats written to older ones, for the first step of a deploy that changes
  them; `build` refuses a format Bails does not know. Fixtures of each format, in `crates/bails/tests/fixtures`, must
  read in every later version. [docs/hosting.md](docs/hosting.md) says how a deploy goes. 0.1.0 writes the session
  format 3 (`SESSION_FORMAT`), which keeps the destination of an intercept (#270), and the page state format 1
  (`PAGE_STATE_FORMAT`), and reads the session formats 1 to 3; sessions and pages' states stored before it start anew.
  Servers that write format 2 do not read a record of format 3: pin `session_format(2)` until every server reads 3.
- **Pages started again after they expired** (#184), as Wicket's `recreateBookmarkablePagesAfterExpiry`:
  `AppBuilder::expired_pages(ExpiredPages::Recreate { notice })` answers a version whose state is gone, asked for by
  `GET` or `HEAD`, with a fresh visit to the page's URL, its state made from the URL's own parameters in a new
  instance, guarded by the access rules (#160) and the page listeners' `making` as any fresh visit, and, with
  `notice`, a warning at its root, the text `page-recreated`. An event of an expired page never runs: without the
  client it is answered with a `303` to the page's bookmarkable URL with the state token it brought, which starts the
  page again; by Ajax with `reload`, as before. A component's resource of such a version stays `410`.
  `ExpiredPages::ErrorPage`, the "page expired" page, stays the default, unlike Wicket's, as a page's `init` may do
  more than read.
- **Intercepts** (#270): send the browser to a page and back to where it was going, as Wicket's
  `RestartResponseAtInterceptPageException` and `continueToOriginalDestination`: a refusal mapped with
  `RequestInfo::intercept::<P>(&params)` (`Mapped::Intercept`), or a handler's `EventContext::intercept::<P>(params)`,
  sends the browser to `P`, and the session remembers where it was going: a page's URL without Bails' own parameters,
  that of the event's page for an event, by Ajax, without the client, over the socket or by a timer, and nothing for a
  resource, a page asked by another method than `GET` or `HEAD`, or a prefetch. `EventContext::continue_to_destination`
  sends it on there once the user signed in, and `PageContext::continue_to_destination` from a page about to be shown;
  `clear_destination` forgets it. It is a path of the application's alone, of printable ASCII without a backslash or a
  control character, encoded or not, and at most 2 KiB, checked when it is remembered and when it is followed, never
  read from a query parameter; never the intercept's own page, nor followed to the page that follows it. A refused
  request keeps it, and nothing else; a login that renews the session keeps it, a logout drops it.
- **A page sends the browser elsewhere** (#296), as Wicket's `RestartResponseException`:
  `PageContext::redirect::<P>(params)` and `PageContext::redirect_home()`, from a fresh visit's `init`, and from `load`
  on a fresh visit or a version shown again, answer with a `303` (`Cache-Control: no-store`), or the Ajax answer that
  says so, to the URL the URL listeners map, with the language and the base path; the page is neither rendered nor
  kept, a version shown again stays stored as it was, and what the page changed in the session and its cookies are
  kept. They give `false`, with nothing done, elsewhere, in `load` before an event's handler say, and for the page
  itself with parameters that write the URL of its visit, so a page never loops on itself. `PageContext::home_url`
  gives the home page's URL wherever a `PageContext` is given.
- **An event's handler or a page sends the browser to another site, with no open redirect** (#372), as Wicket's
  `RedirectToUrlException`: `EventContext::redirect_to_site(url)` and `PageContext::redirect_to_site(url)`, from where
  `redirect` goes, to a payment provider's form or an identity provider's sign-in, only to an origin the application
  lists with `AppBuilder::redirect_origins(["https://pay.example"])`. The URL is parsed as the browser parses it (the
  `url` crate) and sent as it was parsed: written whole, `https://` (`http://` in development), its origin equal to
  an allowed one, whole, no subdomain, no wildcard, no credentials, at most 8 KiB; any other, a relative URL, `//…`,
  `javascript:` or another origin, is an `Internal` error and the browser goes nowhere. An origin that is not one, or
  holds `*`, panics where it is given; an `http://` origin panics at build outside development. The `303`, or the Ajax
  answer, sends the site no `Referer`, and the calls kept for the next page are dropped. A policy's `form-action`, when
  it has one, gets the allowed origins. The tester stops at a redirect to another site and names it,
  `Tester::left_for`. Every other redirect is held to the same origins (#374).
- **Authorization in one place** (#160), `bails::access`, as Wicket's `IAuthorizationStrategy` and wicket-auth-roles:
  a page says what it needs with `DataPage::access`, given its parameters (the URL's on a fresh visit, those its stored
  state gives on the other requests, never the URL's there), and a mounted resource with `Resource::access`; the
  application's `AccessRule`, `AppBuilder::access_rule`, is asked after them, and for the components that
  `ComponentExt::needs` something, which it shows, disables or hides. Each answers `Allow`, `SignIn` (nobody is signed
  in, and signing in could allow it) or `Deny` (the user lacks the right); `Access::for_user` keeps to that, and a
  `Deny` wins over a `SignIn`. Asked on every request, before anything of the page runs: before `init` on a fresh
  visit, before `load` on a version, an event or a component's resource, before an event's component is looked for and
  before its render is spent; a mounted resource before its body is read. A `Deny` answers `403`, the same bytes
  whichever side refused; a `SignIn` sends a page's request to `AppBuilder::sign_in_page`, remembering where it was
  going as an intercept does, and a resource's navigation there, remembering nothing, while it refuses a resource's
  other requests, and is `403` without a sign-in page and on the sign-in page itself. The components' answers are kept
  for one request alone; outside a request, or for a need of another type than the rule's, a component is hidden (and
  its render panics in a debug build). A page's connection for pushes is asked too (#297), `Requested::Push`: as it
  opens, as it opens again, and at a check each heartbeat interval whatever was pushed meanwhile, the first at a random
  moment within it; the page's own access, with the parameters `DataPage::params` gave for the state rendered, as for
  an event, then the rule, with the session as the store keeps it then, and the headers and extensions of the request
  that opened it. A refusal is the `403` of a forged token as it opens; later, a push that reloads the page and ends
  the connection, dropping what waited. A store that fails, or a rule that panics, closes it, and the page opens it
  again. `Pusher::end_session` closes a session's connections on every server at once, and each opens again, asked
  anew. The subscription tokens name the page's mount and carry those parameters now,
  `<topic>~<page>~<mount>~<params>~<signature>`: the tokens of pages rendered before are refused, and their pages
  reload once. A page whose parameters take more than 2 KiB in a token gets no token, and so no pushes. `Pushed`, the
  bus' envelope of a push, carries the mark of `end_session`, a field of Bails' own: one is made with `Pushed::new`.
  The client asks why its connection failed to open again after it had opened, as for a page's first failure, so a
  page whose connection `end_session` closed reloads when the rule refuses it as it opens again.
- **HTTPS only** (#184), as Wicket's `HttpsConfig`, `HttpsMapper` and `@RequireHttps`:
  `AppBuilder::https(Https::host("example.com"))` with `.require_https::<P>()`, or `Https::everywhere()`, answers a
  `GET` or `HEAD` over plain HTTP with a `308` to the configured host and port, never the request's `Host`, and any
  other method with a `403` (`bails::https`). A request came over HTTPS by its URI's scheme, by the mark `Tls` a server
  that ends TLS puts into its extensions, or by `Forwarded: proto=` and `X-Forwarded-Proto` from a proxy the
  application trusts, `Https::behind_proxy`, none by default: the last value of each, and each that names a protocol
  must say `https`; `Strict-Transport-Security` (#188) and the `Secure` Bails adds to
  the cookies of an answer over HTTPS follow that judgment then.
- **A fallback for the paths nothing is mounted at** (#184): `AppBuilder::fallback(…)`, an `async` closure that gets
  the request as an `Unmatched`, its credentials left out, and answers with a `Mapped` redirect or answer, or `None`
  for the page not found. It runs after the mounted pages and resources and never for `/_bails/`; the request
  listeners see its requests as `Resolved::Fallback`, and the statistics as `RequestKind::Fallback`.
- **Request statistics** (#184), as Wicket's request logger: `AppBuilder::request_stats(RequestStats::new())` counts,
  on this server and in any mode, the sessions it started that have not ended, the requests of each second of the last
  minute, how long each route's requests of each kind took on average and at most, with those that failed on the
  server, the ten slowest requests and the ten largest states of the pages (`bails::stats`). `App::request_stats()`, or
  any clone of the `RequestStats`, reads them as a copy, a `StatsSnapshot`, with no lock held across an `.await`. They
  name routes as they are mounted and kinds of requests, never a URL, a query, a session's id or a token, and their
  memory is bounded by the routes. They count with a request and a session listener of Bails' own, so the server's
  adapter sweeps the sessions that ended on their own.
- **A language in the path** (#184): `AppBuilder::language_prefix(true)` lets a path begin with one of the texts'
  languages, as they are written: `/es/orders/7` is the page at `/orders/7`, answered in Spanish before the language
  cookie, the session and `Accept-Language`, and `/es` the one at `/`. The URLs of pages and resources Bails writes in
  answer, links, forms, events, redirects and the sign-in page's, begin with it too, or with the language an event
  chooses with `EventContext::set_language`; Bails' own paths never do. The path's language is kept as the user's
  choice, in the session and the language cookie, only for a `GET` whose `Sec-Fetch-Site` is `same-origin` or `none`,
  never for another site's link. A page mounted under a language's segment panics at `build`. Off by default.
- **The client below a base path** (#199): a page's `<meta name="bails-base" content="/shop">`
  (`bails::ajax::BASE_META`) gives the client the base path its application is served under, and the client sends
  its pushes' connection, its socket's cookies and its downloads below it, `/shop/_bails/…`, so one client serves
  every application. It takes the meta element only as the server writes it; any other content turns those requests
  off rather than send them elsewhere. The page's scripts read it as `Bails.base`.
- **An application under a base path** (#199), as a Java web application's context path and filter path:
  `AppBuilder::base_path("/shop")`, from the configuration and never from a request, checked at `build` (a `/` and
  segments of ASCII letters, digits, `-` and `_`, not `/_bails`, at most 256 bytes). The application answers `/shop`,
  `/shop/` and the paths below it as its pages mounted at their paths within it, and any other request, `/shopping`
  and `/shop%2Forders` too, with a bare `404` that opens no session, sets no cookie and runs no listener; the HTTPS
  guard answers first. Every URL Bails writes begins with the base path, before the language: links, forms, events,
  redirects, `App::url_of`, `App::home_url`, the sign-in page and the destination it sends the user on to, which must
  be below the base path, the expired page's link, the JavaScript client, the assets and head items, the pushes, the
  socket, the downloads and the CSP reports, `/shop/_bails/…`. `App::params_of` takes a URL below it.
  `RenderContext::url_of_asset` writes an asset's URL for a component's markup; a bundle of style sheets writes its
  `url()`s relative to its own folder. `RequestInfo::base_path`, `RequestBegun::base_path`, `Unmatched::base_path` and
  `App::base_path` give it to the listeners, the fallback and tools. The session's cookies keep `Path=/` and the
  `__Host-` prefix and take the base path in their names, `__Host-bails-session.shop` (`shop.admin` for
  `/shop/admin`), so the applications of a host never share a session: `App::session_cookie_name` gives it, and the
  tester reads it. Every other cookie, the application's, the language cookie and the downloads' outcomes, has
  `Path=/shop`, and `Cookie::path` is a path within the application; an application's `__Host-` cookie is refused
  under a base path. `bails-axum`'s `RouterExt::bails_at_base_path` routes the base path, `/shop/` and the paths
  below it to the application, beside other applications and the rest of the site. A proxy that removes the base path
  (#330) and paths written by hand relative to it (#331) are not supported yet.
- **Security: no URL of Bails' own names another host** (#339). Bails never writes a URL of its own, a redirect's
  `Location`, an Ajax answer's `redirect`, a page's links and URL or an asset's, that a browser takes for another
  host's without a scheme, `//…` or `/\…`, with a base path or without. An open redirect is fixed: a request's path
  that began with `/\`, as `/\evil.example` for a page mounted at `/{slug}`, came back in the page's links, in its
  redirects and in the expired page's link as it was, which a browser reads as `//evil.example`; a `\` of a request's
  path is now written back as `%5C`, the same segment for the routes. A URL Bails would write so is a `debug_assert!`
  failure in development and is written with one `/` otherwise; a redirect to one, `Mapped::Redirect("//host/")` of a
  request listener's too, is refused as an `Internal` error, while another site's URL written whole, `https://…`, is
  followed as before. The JavaScript client goes nowhere for an answer's or a push's `redirect` to such a URL, and
  logs an error.
- **Security: no redirect to what is not a page, and no `Referer` to another site** (#372). A redirect to a URL of
  another scheme than `https` or `http`, `javascript:` or `data:`, is refused as an `Internal` error, a request
  listener's `Mapped::Redirect` and a resource's `Answer::redirect` too, which also refuses `//…` and `/\…` now; the
  client follows an answer's or a push's `redirect` only to an `http:` or `https:` URL, so one to `javascript:` runs no
  script with a policy that would let it. A redirect to another site's URL carries `Referrer-Policy: no-referrer`, and
  the client adds `<meta name="referrer" content="no-referrer">` before it goes to another origin, so the page's URL,
  with its state token, never reaches the other site, whatever the application's `Referrer-Policy`.
- **Security: Bails never sends the browser to an origin the application did not list** (#374), but for the HTTPS host
  `AppBuilder::https` names. Every redirect it answers with is checked at the last moment, as it becomes the answer,
  against `AppBuilder::redirect_origins`, whichever code wrote it: a request listener's `Mapped::Redirect`,
  `Mapped::Intercept` and `Mapped::Answer`, the fallback's, a resource's or a component's resource's `Answer`, any
  `3xx` whose `Location` it set, with `Answer::header` or `Answer::with_status` too, a redirect an Ajax listener puts
  into an answer, the URL a double submit goes to again, and a push's, `Push::redirect` or written by hand. A path of
  the application's goes as before; another site's URL goes only to a listed origin, as it was parsed, with
  `Referrer-Policy: no-referrer`. Any other is an `Internal` error, logged with the URL's origin alone, never its path
  or query: a request listener's mapping is logged and the failure's own answer goes; the fallback's, a resource's and
  an Ajax listener's answer is the error's; a push is dropped whole on each server the bus brings it to, before any
  page gets it or it is kept. So a value of the request passed to any of them is no open redirect.
- **Security: a render spent in a SQL database whose commit fails is not spent** (#362). `bails-sqlx` reads every
  statement to its end: `sqlx`'s `fetch_optional` stops after the first row and drops the error the statement's end
  brings, and a database commits a statement outside a transaction at its end. A spend's `INSERT … RETURNING` whose
  commit failed, as SQLite's in the rollback journal's mode, whose commit waits for the readers past the busy timeout
  and is then rolled back, answered `Spend::First` with no row in the renders' table, and the render's next spend
  answered `Spend::First` again, running its event twice; now the spend fails. A record's insert (#155) whose commit
  failed gave the key of a row rolled back; now it fails too.
- **SQLite busy, then free** (#254): a statement of `bails-sqlx` that SQLite refuses as busy (`SQLITE_BUSY` and its
  extended codes), once the pool's busy timeout passed, runs again, 4 times in all, after a pause a little longer each
  time, with a random part. Such a statement changed nothing, so its next run is its first, a spend's too. No other
  error runs again, and no other database's. The crate's documentation says how to set up SQLite under load: WAL,
  `synchronous = NORMAL`, and a busy timeout that fits. The store suite's failures name what the database answered.
- **Templates' white space compressed** (#184), as Wicket's `compressWhitespace`, but in every build and mode: each
  run of white space in a template's text becomes one newline, when it holds one, or one space, when the crate
  compiles and when development reads the template again. A run is never removed, so the space between two inline
  elements stays. The text inside `<pre>`, `<textarea>`, `<script>`, `<style>`, `<listing>`, `<xmp>` and an element
  with `bails:keep-whitespace` stays as it is, as do comments, CDATA sections and attributes; `bails:keep-whitespace`
  takes no value and is never written. `#[template("page.html", whitespace = "keep")]` keeps a template's white space,
  and that of the layouts it extends, as written; `whitespace = "compress"` is the default. A rendered page's text can
  differ from before in its white space only.
- **Templates' comments stripped** (#322), as Wicket's `stripComments`: `#[template("page.html", comments = "strip")]`
  leaves a template's comments, and those of the layouts it extends, out of the page, when the crate compiles and when
  development reads the template again; `comments = "keep"` is the default. The `strip-comments` feature of `bails`
  makes `strip` the default of every template in the build: features add up across a build's crates, so any crate that
  turns it on strips the comments of all, and a template keeps its own with `comments = "keep"`. The comments inside
  `<script>`, `<style>`, `<textarea>`, `<title>`, `<pre>`, `<listing>`, `<xmp>`, `<plaintext>`, `<iframe>`,
  `<noembed>`, `<noframes>`, `<noscript>` and an element with `bails:keep-comments` stay, as do conditional comments,
  CDATA sections, attributes, and a comment whose leaving out would join a `<` or a character reference to what follows
  it; `bails:keep-comments` takes no value and is never written. The text on both sides of a comment keeps its white
  space, compressed as one run when the template compresses it.
- **The development aids** (#184), as Wicket's Ajax debug mode and its debug bar, in `Mode::Development` only:
  `AppBuilder::client_log(true)` logs each Ajax call in the browser's console, as it goes and as its answer comes,
  every token cut to its first 4 characters and password fields hidden; `AppBuilder::debug_bar(true)` shows at the
  bottom of each page the size of its state, the size of the session's data and its version, from the page's
  `<meta name="bails-debug">` and then each event's answer, whose new `debug` field (`bails::ajax::DebugSizes`) holds
  them. Both come from `/_bails/debug-<hash>.js` and `/_bails/debug-<hash>.css`, built from `client/src/debug.ts`
  apart from the client and served only to such an application, so only to the machines near it (#272).
  `Mode::Production` never writes nor serves them, even when asked, and logs a warning at `build`. The counter example
  turns both on.
- **The home page** (#184), as Wicket's `getHomePage`: `AppBuilder::home::<P>()` names it, page `P` with its default
  parameters; without it, it is the page mounted at `/`, if one is. `EventContext::redirect_home` sends the browser
  there, as a sign-in does when nothing was remembered of where the user was going; `App::home_url`,
  `EventContext::home_url`, `RenderContext::home_url` and `RequestInfo::home_url` give its URL, which the URL listeners
  map as every URL Bails writes; and the default error pages link to it (`ErrorPage::home_url`). A home page that is
  not mounted, or whose default parameters do not fit its path, panics in `build`.
- **Sessions that ended** (#181): `SessionStore::take`, which gives `true` to the one call that ends a session that
  lives, and `SessionStore::take_expired`, which tells of each session that ended on its own once, to one of the
  servers, `Forgotten::Expired` or `Forgotten::Evicted`. The store in memory tells of those it finds expired and those
  it lets go when full; the SQL store of the rows its cleanup, its saves or `take_expired` deleted, and its `Dialect`
  says how with `SessionSaving` and `SessionTaking`; the Redis store notes each session's expiry in a sorted set,
  `<prefix>:{sessions}:expiries`; the sealed store cannot tell. A save of a session's id whose record expired, as when
  a browser brings back the cookie of a session that ended, tells of the session that ended. `bails-test`'s session
  store suite checks it.
- **Resumable pages** (#578): with `AppBuilder::resumable_pages(ttl)`, off by default, a session that ended on its
  own leaves its pages set aside for `ttl` for the user a login named with `EventContext::renew_session_for(user)`
  (or `ResourceContext::renew_session_for`), and that user's next login moves them to its new session, under the URLs
  they had; another user's login finds none, and a logout removes them as always. `StateStore::set_aside` and
  `StateStore::claim` do it, with `StateStore::sets_aside`: in `MemoryStore`, and in a `BackedStore` whose `Backing`
  lists a session's pages (`Backing::lists_pages`, `Backing::pages`), as the disk, session-file, SQL and Redis
  backings do. The sweep of the sessions runs for it, and a version of a page is kept at least the idle timeout and
  two sweeps. `bails_test::stores::StoreSuite::set_aside_pages` and `bails_test::backings::BackingSuite::listing`
  check a store and a backing.
- **Component listeners** (#181): `ComponentListener`s, added with `AppBuilder::component_listener`, hear each
  visible component start and finish rendering (`render_started`, `render_finished`), in a page and in an Ajax answer,
  with a `ComponentInfo`: its path, its type (`Component::type_name`, new, which wrappers forward) and the mode. Their
  `tag` changes the start tag of each component's element through a `ComponentTag` (`set`, `set_flag`, `append`,
  `remove`, and `attribute` to read), after the component's and its behaviors' changes and the Ajax attributes. It
  may not change what Bails wrote on the tag (event URLs, a form's `action`, `method` and `enctype`, a control's
  `name`), nor `id`, `nonce`, `style`, `srcdoc`, `on…`, `data-bails-…` and `bails:…`, nor what drives another
  attribute, sends the page elsewhere or opens a frame: `to`, `from`, `values`, `by` and `attributeName` of an SVG
  animation, a `<meta>`'s `content` and `http-equiv`, a `<base>`'s `href`, an `<iframe>`'s `sandbox` and `allow`;
  a URL it writes is of the web,
  `mailto:`, `tel:` or none, or an image's `data:image/…`. A refused change fails the render in `Mode::Development` and
  is left out with a warning in `Mode::Production`, without its value. A panic is logged and its changes left out.
- **Page listeners** (#181): `PageListener`s, added with `AppBuilder::page_listener`. Their guards run before the work:
  `making`, before a fresh visit's `init`, with the URL's parameters (`PageStart::params::<P>()`); `reopening`, before a
  stored version is shown again by a reload, the back button or the redirect after an event, before its data load
  (#266); and `handling`, before an event's handler or a component's resource, by Ajax, a link without the client, the
  socket, a timer's tick, and a resource's `GET` and `POST`. An error refuses the request with its own kind,
  `Error::forbidden` (new) as a rule: nothing runs, nothing is kept, and no render is spent; a panic in a guard is a
  `500`. The rest hear: `made`, `loaded`, `event_handled` with whether the state changed, `saved`, `render_started` and
  `render_finished` (`Rendered::Page` or `Rendered::Ajax`), and `expired`. A `PageInfo` gives the page's type, route,
  instance, version and the request's extensions, and its state only to a listener that names its type
  (`PageInfo::state::<P>()`).
- **Session and application listeners** (#181): `SessionListener`s, added with `AppBuilder::session_listener`, hear a
  session `created` once the store keeps it, `renewed` by a login, its `language_changed`, and `ended`, with a
  `SessionEnd`: a logout, in the request that takes the session's record; a record a request finds expired by the
  application's clock or unreadable; and the sessions the store forgot on its own, in `App::sweep_sessions`, which
  `bails-axum` runs every `AppBuilder::session_sweep` (a minute) from the first request, when the application has
  session listeners, until it stops. Each ends once, on one server. A `SessionEvent` gives the session's key, never its
  id, its language, its data decoded when asked, and the request's extensions. `ApplicationListener`s hear `started`
  at the end of `build`, and `stopping` when the server calls `App::stop().await`, each within
  `AppBuilder::stop_timeout` (30 seconds). A listener's panic is caught and logged, and the others still run. A
  login now moves a kept session's record to its new id even when nothing is left in it.
- **Texts** (#11): Fluent bundles per language, the application's and each template's, looked up by component path,
  with `Texts::check` for the tests.
- **Texts in a template's attributes** (#242): `bails:message-placeholder="search-hint"` writes the attribute
  `placeholder` with the text `search-hint`, in the page's language, escaped: on a plain element or an enclosure's, a
  text of the component whose markup holds it, as a `<bails:message>`'s; on a component's element, one of that
  component. An Ajax update writes it again in the request's language, and `Texts::check` finds the texts these
  attributes use. Only attributes people read or hear take one: `title`, `alt`, `placeholder`, `label`, `abbr`, the
  `aria-` labels and descriptions, and `value` on an `<input>` of type `submit`, `button` or `reset`; the macro refuses
  the others (a text is never code nor a URL), a key that is not one, and an attribute the element writes itself. The
  code that writes the attribute wins, as over a value the template wrote.
- **A text as a model** (#243): `Text::new("count").with("count", n)`, a text of the bundles with its arguments, in no
  language yet, is what a model gives a `Label` or an attribute to show in the language of each render:
  `Label::text("count", |book: &Book| Args::new().with("count", book.len()))`, a closure that gives a `Text`, and
  `set_attribute("title", |row: &Row| Text::new("remove.title").with("name", …))`. It is looked up as a text of the
  component that shows it, so an Ajax update, or a change of the language, shows it in the request's language; it is
  escaped once, with its arguments; a missing text, or a key that is not one, fails the render in every mode. A text
  goes only into the attributes a template's text goes into (#242): another name, as `onclick` or `href`, panics as
  the component is built, and `value` takes one only on an `<input>` whose template's `type` is `submit`, `button` or
  `reset`. A plain string goes into any attribute, as before. A `Text`, and `Args`, can be kept in a page's state.
- **Numbers, amounts and dates in the request's locale** (#244): a request has a locale besides its language,
  `RenderContext::locale` and the handlers' and resources' `locale()`: its language, with the region the user chose
  or the browser asks for, `es-PA` for `es`. The texts write numbers and dates with Fluent's `NUMBER` and `DATETIME`
  and their options (`style: "currency"`, `currency: "USD"`, `dateStyle: "long"`, …), checked when the texts are read;
  a decimal (`rust_decimal::Decimal`, `Arg::decimal`) and a date or a date and time (`chrono`'s, `Arg::date`,
  `Arg::date_time`) are arguments of their own, exact, never floats, written in the locale with no function, while an
  integer or a float is written as before unless `NUMBER` writes it. `bails::format::{Number, Date, DateTime}` write
  them in code, and as a `Label` or an attribute in the locale of each render; `Language::first_day_of_week` and
  `Language::uses_12_hours` tell how a locale's week and clock go. The data is the Unicode CLDR's, compiled in by
  ICU4X, behind the default feature `formats`: without it the program is smaller, and numbers and dates are written
  plain. Amounts and percentages use ICU4X's experimental formatters, pinned to `icu_experimental` 0.7.
- **Fields in the request's locale** (#244): `TextField::new(lens).localized()` shows its value and reads what the
  user types as the request's locale writes it, with `Convert::from_text` and `Convert::to_text`, which default to
  `from_input` and `to_input` and which Bails' integers, floats, decimals, dates, times and dates with times implement:
  `1234,5` and `31/12/2026` in Spain, `1234.5`, `12/31/2026` and `2:30 PM` in Panama. A number is read strictly: the
  locale's decimal separator, its group separators only between groups of its sizes, and no number whose only
  separator is a group `.` or `,` with three digits after it, which the other convention reads as a fraction; it is
  written without groups, so it reads back. A date needs its year in full, or is ISO 8601's. At most 256 bytes of
  input and 64 digits in a decimal (`Arg::decimal` and `Number::decimal` too): more is refused, never truncated. A
  localized field on an `<input>` of type `number`, `date`, `time`, `datetime-local`, `month`, `week` or `range` fails
  the render. The errors of Bails' converters carry an `$example` of what they take, in the field's locale. A
  `Range`'s bounds are the message's arguments as they are any text's, so a decimal or a date shows in the locale:
  its type converts into an `Arg` (it was `Display`). The crud example's price is localized.
- **The size of a form's input** (#379): a field says how many characters each of its values takes at most,
  `Field::max_length`; a `TextField` takes 4 096 (`TEXT_FIELD_MAX_LENGTH`) and a `TextArea` 16 384
  (`TEXT_AREA_MAX_LENGTH`) unless `.max_length(n)` says another number, and writes it as the element's `maxlength`,
  where the element takes one, unless the template's is smaller. Longer input is refused with `too-long` and `$max`
  before it is converted, and is not kept: the field shows empty with its message. A line break sent as CRLF counts as
  one character. A refused form keeps its fields' input, with its messages, within the room the page's state leaves
  under `AppBuilder::state_limit`, less 2 KiB for what its error handlers add; when it takes more, the fields with an
  error drop their input first, then the others, which get the message `input-not-kept`, the field sent the most bytes
  first and, of those sent as many, the last in the form first; should the error handlers' messages still not leave
  room, the input is dropped whole. So a form refused with more input than the state takes, a choice sent a value of
  100 000 characters as well, answers with its messages, by Ajax and without JavaScript, no longer with the error page
  `500`. A message's `$input` shows at most the first 256 characters of what the field was sent, then `…`.
- **The language a user chose, kept in a cookie** (#224): `AppBuilder::language_cookie(LanguageCookie::new(name))`
  keeps what `set_language` chose in a cookie as well as the session, for 180 days, and with `.domain(…)` across the
  hosts under it. A request's language is the cookie's, when it names one of the application's languages exactly,
  then the session's, then `Accept-Language`'s. A choice the application doesn't speak, or `None`, removes the cookie;
  a logout keeps it. `Texts::speaks` gives the application's language a language matches.
- **A page's `<html lang>`** (#252): in an application with texts, a page whose `<html>` has no `lang` gets the
  language its request is answered in, one of the application's, and `dir="rtl"` for a language written right to left
  (`Language::is_right_to_left`). A template's own `lang` stays. A change of the language renders the page anew, by Ajax
  too, so its `lang` follows.
- **Attributes of a page's `<html>`** (#262): a component sets them while it renders, with
  `RenderContext::html_attribute(name, value)` and `append_html_attribute(name, value, separator)`. That lets it style
  the whole page, as a theme does, when the page's `<body>` is no component. They are written escaped into the `<html>`
  of a whole page, after the template's own, with appended words added once, each escaped alone. In an Ajax answer,
  which never replaces `<html>`, the calls do nothing: a handler whose change shows there loads the page anew. A name is
  a lowercase ASCII attribute name. Event handlers (`on…`), `lang`, `dir` and `xmlns` are refused, as is a separator of
  other than ASCII spaces, commas and semicolons: an error in development, logged once and left out in production.
- **Resources** (#26, #27, #179): files, downloads and JSON at URLs of their own, and URLs that answer for a component.
  Downloads by Ajax: a handler hands the browser a file without leaving the page, at a URL sealed to the session and
  the page and good for one use, in a blob, a hidden frame, a new window or the same window, and the component hears
  how it went; without the client, the event's answer is the file.
- **Uploads to resources** (#178): a mounted resource (`Resource::BODY`) or a component's resource
  (`Component::resource_body`) takes its body whole, as before, or streamed (`ResourceBody::streamed`), piece by piece
  as the client sends it (`ResourceContext::body_stream`, a `BodyStream`), into a `FileSink` or anywhere else, with a
  limit of its own; past it, `413`, and the sink deletes what it kept, as it does when the body breaks off. A streamed
  body keeps the application's body limit unless its resource names a larger one. Nothing of a body is read before
  the method, the access rule and, for the application's pages, the request token in the `Bails-Token` header were
  checked, so a client that waits for `100 Continue` never sends a body that would be refused; a `Content-Length` past
  the limit is refused unread; a token in a form's body is checked once the body was read, within its limit. A body
  that stops coming for longer than `AppBuilder::body_idle_timeout`, 30 seconds by default, is answered with `408`. A
  streamed body with a `Content-Encoding` is refused with `415` unless its resource takes it (`ResourceBody::encoded`):
  Bails decodes nothing. The body of a `GET` is no longer read. New error kinds: `TooLarge` (413), `TimedOut` (408)
  and `Unsupported` (415). The tester posts bodies to resources, whole or in pieces, and breaks them off
  (`Tester::post_resource`, `Tester::post_component_resource`).
- **Multipart bodies of resources** (#178): `ResourceContext::multipart` reads a `multipart/form-data` body as it
  comes, its fields and its files, which Bails keeps (`Files::Kept`, as `UploadedFile`s deleted with the request) or
  gives to the application's `FileParts` (`Files::Parts`), within `MultipartLimits`: the parts, each field and the
  fields together, the files and each file, the headers of a part and the names of the files; past one, `413`, or
  `400` for a name too long, with no file kept, while a file too large or refused is dropped alone. The parser takes
  the body 8 KiB at a time, one piece once it handled the last, and the headers of a part, or the bytes before the
  first boundary, past their bound fail the body as they come: this holds for forms' submits with files too, which
  get the idle timeout and the early `413` of a `Content-Length` past their limits as well. A boundary longer than
  RFC 2046's 70 characters, and a part that is a `multipart/mixed` body of its own, are refused with `400`. The tester
  sends fields and files to resources (`ResourcePost::field`, `ResourcePost::attach`).
- **A room for the uploads kept at once** (#307): `AppBuilder::upload_room` bounds the bytes of every file Bails keeps
  for its file fields and for resources' multipart bodies (`Files::Kept`), in memory and on disk, across requests, and
  `AppBuilder::upload_room_per_session` each session's share of them, the requests without a session sharing one; both
  off by default. The bytes are counted as they come, before they are kept, and given back when the file goes: its
  request ended, it was persisted, refused or broken off, or its request's future was dropped as its client went away;
  a body whose `Content-Length` says its files cannot fit is refused before any of them is kept. Past it, a form's file
  is refused alone (`file-no-room`), the form showing its error with the rest of its input, and a resource's body with
  `503` and `Retry-After`: a new error kind, `ErrorKind::Unavailable`. `App::upload_room` tells what the files take, the
  sessions keeping some and the refusals, which are logged at most once a minute. The examples' site gives the album
  and the claims a room of two forms' files, and one per session.
- **Security headers** (#188): `X-Content-Type-Options: nosniff` and `Referrer-Policy:
  strict-origin-when-cross-origin` on every answer, framing refused to other sites and `Cross-Origin-Opener-Policy:
  same-origin` on HTML answers, and HSTS over HTTPS when asked; each changed or turned off with
  `AppBuilder::security_headers`, and the application's own header wins.
- **Development mode only for the machines near it** (#272): an application in `Mode::Development`, whose error pages
  show details, answers only loopback, private and link-local peers, and every other with `403 Forbidden`, logged
  once; `AppBuilder::development_from_anywhere(true)` lifts this. The peer is the `bails::app::PeerAddress` a server's
  adapter puts into each request, which `bails-axum` copies from Axum's `ConnectInfo` when the router is served with
  `into_make_service_with_connect_info::<SocketAddr>()`, as the examples are; a request without it is answered, with
  a warning logged once.
- **Pages that reload by themselves in development** (#255): with `AppBuilder::live_reload(true)`, the pages of an
  application in `Mode::Development` reload when a file development reads again changes: a template a page rendered,
  an asset, or a `.ftl` file of the texts' directories. Each page subscribes, in its `<html>`, to the application's own
  topic of development with a signed token, and its connection looks at the files at the poll interval, at least 100 ms
  apart, by their time and size; on a change the application pushes a reload to that topic, so to its own pages only.
  It needs the runtime's `Timer`, which `bails-axum` gives. Off by default, and never in production.
- **Texts read again while the application runs** (#246, #255): `App::reload_texts` reads the application's texts
  again from their sources, the directories of `TextsBuilder::dir` as they are now and the sources added as they
  were, and in `Mode::Development` a request does when a `.ftl` file of those directories was added, removed or
  changed, looked at once per `AppBuilder::poll_interval`. Each request answers with the texts it started with to its
  end, and `App::texts` gives those of now. New texts that cannot be read, or in which `Texts::check` finds a problem
  the texts before did not have, are not taken: the texts stay as they were, and development logs why.
  `TextsBuilder::dir` now reads its directory when the texts are built, and reports there, as before, what it cannot
  read; it reads a file only when it is inside the directory, symbolic links resolved, and holds at most 4 MiB, so a
  link out of it, or a file too large, is a problem.
- **`bails:asset` in a template's `<bails:head>`** (#255): `<link rel="stylesheet" bails:asset="cart.css">` and
  `<script type="module" bails:asset="cart.js"></script>` ask for the file next to the template, or to the layout
  whose head holds them, compiled in as an asset as by `asset!`: named below the path of the template's module, read
  again in development, and served by every application without `AppBuilder::asset`, since the macro registers it
  with `inventory`. That works where `inventory` does (Linux, macOS, iOS, FreeBSD, Android, Windows, and WebAssembly
  when the module's constructors run); elsewhere nothing is registered. A missing file, a path out of the folder, the
  attribute on another element, or two files with one path in a template's chain do not compile. A template read
  again in development may not ask for an asset it did not ask for when it was built.
- **`asset!`, assets next to their code, read again in development** (#255): `asset!("cart.css")` makes an `Asset` of
  the file next to the code that calls it, as Wicket's package resources, named below the path of its module
  (`shop/cart/cart.css`), with the content type of its extension, or the one given. In `Mode::Development` such an
  asset built with debug assertions is read again when its file changes, looked at once per
  `AppBuilder::poll_interval` and hashed only when its time or length changed: its URL has the hash of the file as it
  is now, and the answer, to the URL of any version of it, is the file, with `Cache-Control: no-cache` at the URL of
  another version. Production keeps the compiled content and its URL. A rustdoc link to the module `bails::asset`
  now names it as one, ``[`bails::asset`](mod@bails::asset)``, since the macro has its name. The examples' style sheets and scripts use it.
- **Templates read again in development** (#255): in `Mode::Development` a template whose file, or a layout's,
  changed is read again on its next render, looked at once per `AppBuilder::poll_interval` (250 ms by default), and
  renders its new markup without a rebuild. A change to its components (its `bails:id`s, their kinds, enclosures,
  fragments or layouts) is an error page that asks for a rebuild. Only builds with debug assertions record the files,
  and only files under the crate's directory are read, up to 1 MiB each; `Mode::Production` never reads them. The
  template parser and the layouts' merge moved from `bails-macros` into the new crate `bails-template`, which both
  use.
- **Content Security Policy** (#183): a strict `Content-Security-Policy` on HTML answers by default, enforced in
  development too, with a nonce of 128 bits per answer on the client, the head items and the plain `<script>` and
  `<style>` of templates; sources allowed per directive, a policy that only reports, an endpoint that logs the reports
  with limits, and `frame-ancestors` from the framing, which can name the sites that may show the pages. The tester
  fails on a page or an Ajax update the policy refuses, and the browser tests on any violation.
- **Compressed pages give no secret of Bails' away** (#210, BREACH): each answer, a page or an Ajax answer, masks the
  session's request token with a random pad of its own, the pad then the token's HMAC XOR the pad, which the server
  unmasks before it compares in constant time, and keys its links with a random nonce of its own, which the key
  carries; so no two answers hold the same bytes for either. A link's key is 30 characters, 8 more than before, which
  cost the big page of #38 256 bytes gzipped, 58,157 in all (`docs/benchmarks.md`). The push tokens and the page's
  public id stay the same over a page's answers, as the client compares them. `docs/hosting.md` lists what a page
  holds of its session, why none of it is given away, and what is left to the application when its pages are
  compressed.
- **The policy's reports through the Reporting API** (#202): `Csp::report_to(group, url)` sends the reports of
  violations to a collector of the application's as the policy's group of `report-to`, with a `Reporting-Endpoints`
  header next to the policy, and `Csp::log_reports()` names Bails' own endpoint as the group `bails-csp` while keeping
  `report-uri` for Firefox and Safari. Both go only on answers to requests over HTTPS: Chrome sends the reports of the
  Reporting API to `https:` URLs alone, and, given a group, no longer to `report-uri`. The endpoint takes Chrome's
  batches of `application/reports+json` of up to 128 KiB, which come whole within 10 seconds, and logs ten of a body at
  most, each for a token of its bucket; it logs the URLs of a report without their query, fragment and user, leaves
  out the characters that turn text, and does not log the other kinds of reports.
- **Head items for every page** (#182): `AppBuilder::head` adds style sheets, scripts, icons, links and `<meta>`s
  to every page, or to the pages of a type or mounted under a path, before or after the components' items, and to
  their Ajax answers; `AppBuilder::head_decorator` sees and changes all the items of each page and Ajax answer, to
  reorder, drop, replace or add them, defer scripts or move them to the end of the `<body>`. Items are never inline
  code: a URL of another scheme than `http` and `https`, with a user name or a backslash, is refused wherever it comes
  from; scripts and style sheets take `integrity` and `crossorigin`, and get the page's nonce from the page alone. Two
  items of one key that differ in kind, integrity, `crossorigin` or module against classic fail in development; in
  production the application's wins, with a warning. `HeadItem`'s `key()` gives a `Cow<str>`, and `HeadKind` has
  two more kinds.
- **Bundles** (#182): `AppBuilder::bundle` serves several assets as one file, written once for the head items that
  ask for any of its parts, in production; development writes the parts, and `AppBuilder::bundling` decides
  otherwise. `Bundle::styles` joins style sheets at startup, their relative `url()`s made paths from the root without
  `.` and `..` segments, their source map comments dropped, and refuses an `@import`, a URL that climbs above
  `/_bails/` and a sheet that does not close what it opens; `Bundle::covering` is a file the application's bundler
  made, trusted to hold its parts. A part asked for otherwise than its bundle is written keeps its part, with a warning
  in development. A bundle's items carry its `integrity`, and `AppBuilder::asset_integrity` gives every asset's items
  theirs (`Asset::integrity`). The workshop example bundles its two style sheets.
- **Minified assets** (#323), as Wicket's minified resources and its JavaScript and CSS compressors: `asset!` and a
  template's `bails:asset` compile in the file next to theirs named as minified, `cart.min.js` for `cart.js`
  (`Asset::minified` for an asset made otherwise), and `AppBuilder::minifier` takes a `Minifier` of the application's,
  run once for each asset without one when the application is built; Bails brings none and depends on none. In
  `Mode::Production` the head items of an asset take its minified form, and in development the asset as written;
  `AppBuilder::minifying` says otherwise. Each form is served at the URL of its own content, with its own `integrity`,
  in both modes, so the URL of a minified form never answers with the file; a bundle of style sheets is joined of its
  parts' minified forms, made once the application is built, whatever the order of `bundle` and `minifier`. A
  minified file outside the crate's directory, as through a symbolic link, does not compile, and an error of the
  minifier stops the build, naming the asset.
- **Push** (#13, #14, #139): to a topic, a session or a page, over server-sent events or WebSockets, across servers,
  catching up after a reload.
- **Tester** (#8): drives the application in memory, with or without JavaScript, by component path: forms, Ajax
  answers, resources, pushes and the downloads a handler orders (#179). A `Probe` checks that a component which wraps
  a form, a field or a button, with another state, forwards every answer the form asks of it (#384).
- **Widgets** (#23, #155): the dialogs, notifications, tabs, wizard, data table, drop-downs, date pickers, chips,
  auto-completes, uploader, buttons that copy and menu (#113) of Advanced Widgets; their browser side is built by
  Advanced Widgets from its own source and vendored from a release of it (#119). A CRUD panel built on them: records
  listed, searched, sorted and paged, created and edited in a dialog with the application's own form, and deleted
  after a question, each at the version it was read at. A form inside that record form, one that checks its input as
  the user types or an independent one, works as anywhere else, and the record's file fields are left out of such a
  check (#384).
- **Narrow columns keep their sort link** (#1491): a column of a grid scaled to a narrow page keeps the link that names
  and sorts it, where the column's handle and arrows could leave it no room; the arrows give way first.
- **Widgets rendered on the server** (#229): the widgets become plain Bails components one by one, rendered on the
  server in the markup Advanced Widgets' style sheets, themes and looks draw unchanged, with a small module of Bails'
  own in the browser, plain TypeScript built by `widgets/scripts/build.mjs` into `crates/antilia-widgets/modules/` and
  committed; CI fails on a stale build. The notifications are the first: `Notifications<S>` writes the page's feedback
  messages as notifications, escaped as text, in the page's language and in the look a model gives
  (`Notifications::look`), shown without JavaScript too, whose close buttons then post the component's own form and
  load the page's next version without them. The module keeps those shown while Ajax updates the page, even its whole
  body, closes each after its time, by its button, with Escape and past the stack's maximum, waits while the pointer
  is over one or the focus in it, moves the focus on, and shows those of `cx.notify` from the page's templates.
  `Notifications` is no longer a `Widget`: `NotificationsOptions` and `Titles` are gone, `Position::name` gives a
  position's name, and the page no longer loads Advanced Widgets' `notifications.js`. `cx.notify` is unchanged and
  needs JavaScript; messages that follow the browser to the next page and render on the server wait for #278. The
  icons are Material Design's, under the Apache License, Version 2.0 (`NOTICE`). The tabs are the second: `Tabs` also
  writes the menu of all tabs, `hidden`, its entries links to the page at each tab as the tabs are, so a page without
  JavaScript follows them. Their module shows a tab's panel at once and sends `select`, a lazy panel `aria-busy` until
  the answer; a select the server refuses, a tab it no longer shows, chooses the tab shown before again, its panel
  shown and the focus back on it. The arrow keys of the tabs' orientation, Home and End choose the tab the focus goes
  to; the menu's button shows while the tabs overflow their list, after an update of them too, and the menu opens by
  the pointer or the keys, Escape, a click outside, a scroll or a resize closing it, its entry choosing its tab, which
  comes into view. They take their look as the other parts the server writes (`Tabs::look`), and give it to the
  widgets in their panels. `TabsOptions` is gone, the tabs' element is no longer a widget's (`data-antilia`,
  `data-antilia-options`, `data-bails-widget`), and the page no longer loads Advanced Widgets' `tabs.js`. The menu is
  the third: `Menu` writes its bar and its submenus whole, with their roles and states (`menubar`, `menu`,
  `menuitem`, `aria-haspopup`, `aria-expanded`, the current item and the items holding it, the one item of the bar
  that takes the focus with Tab), and a menu whose submenus open in place has those holding the current item open, so
  a page without JavaScript shows them too; the drop-downs that pop up still need it (#313). Its module opens and
  closes the submenus by a click, as the pointer rests on them when the menu says so, and by the keys of the WAI-ARIA
  menu bar, reversed right to left, a menu opening its submenus in place walked as a tree; places those that pop up
  below or beside their items, inside the window as the page scrolls; closes them on an item chosen, a click outside,
  Tab and the focus leaving; and keeps across an update of the menu, which morphs it as any component, the submenus
  the user opened or closed and the item of the bar that takes Tab. An item's event the server refuses leaves the menu
  as it rendered it. It takes its look as the other parts the server writes (`Menu::look`). `MenuOptions` is gone,
  the menu's element is no longer a widget's (`data-antilia`, `data-antilia-options`, `data-bails-widget`), and the
  page no longer loads Advanced Widgets' `menu.js`. A tooltip per item and items read from the state wait for #314
  and #315. The dialog is the fourth: `Dialog` writes, while it is open, its backdrop and a `dialog` that is
  `aria-modal`, named by its title when `Dialog::labelled_by` gives its `id`, with the classes of its look, its size
  and what its header does; its element says the rest (`data-antilia-dialog`, which counts its openings,
  `data-close-on-escape`, `data-close-on-click`, `data-trap-focus`, `data-width`, `data-close-label`). Its module
  gives a dialog that opens the focus, on its first field; keeps it in the dialog on top, Tab and Shift+Tab going
  round, and gives it back as the dialog closes, by the user or by the server, to the element that had it; closes the
  dialog on top at once by Escape, unless an element in it took that Escape, as a menu closing its submenu, by its
  cross and by its backdrop, and shows it again with the focus in it when the server refuses the close; moves it by
  its header, inside the window, and folds it by a double click; sets its width, a length checked against a strict
  pattern, through the CSSOM; titles its cross and names it by its title when the server did not; and keeps across an
  update, which morphs it as any component, where it was moved, whether it is folded and the focus. `DialogOptions`
  is gone, the dialog's element is no longer a widget's, and the page no longer loads Advanced Widgets' `dialog.js`.
  Its cross without JavaScript, a close the application refuses and Advanced Widgets' own scrollbar in it wait for
  #327, #328 and #329. The drop-downs are the fifth: `Dropdown` and `MultiDropdown` write, after the `<select>` the
  form sends, a button that shows the choice, or a chip for each of three choices and one for the rest, each with an x
  named by `Remove {0}`, and a listbox of the options, in their groups, `aria-selected`, with a filter from eight
  choices (`DropdownOptions::filter_threshold`) and the text that says nothing matches; and a `<template>` of the parts
  the module draws the button with. Their module hides the `<select>`, sends the focus a label gives it to the button,
  which takes the label's name, and opens the list by a click and by the keys: the arrows, Page Up and Down, Home and
  End, a letter to the next option it starts with or into the filter, which matches without case or accents; Enter
  and Space choose, Escape closes the list before a dialog around it, Tab closes it and goes on, and Backspace or
  Delete on the button of several leaves the last choice out. It places the list below its button, or above it
  without room, inside the window as the page scrolls; sends the `<select>`'s `change` as the browser does, so
  `on_update` and the form take it; shows again the choices the server took when it refuses a change; and keeps
  across an update, which morphs the drop-down as any component, the open list, its filter and its active option.
  Without JavaScript the `<select>` is the field (`styles/no-script.css`). The drop-downs' element is no longer a
  widget's (`data-antilia`, `data-antilia-options`, `data-bails-widget`), and the page no longer loads Advanced
  Widgets' `dropdown.js`. Options a choice disables and Advanced Widgets' own scrollbar in the list wait for #335 and
  #329. The auto-completes are the sixth: `Autocomplete` and `MultiAutocomplete` write, after the `<input>` the form
  sends, with the keys chosen apart by commas, a field with a chip for each choice, its x named by `Remove {0}`, and a
  box to type in, which has no name, so a form never sends it, and is hidden while an `Autocomplete` has its choice;
  an empty listbox with its status; and a `<template>` of the option, the mark of a match and the chip the module
  copies. Their resource `choices` gives the provider what was typed without its control characters and trimmed,
  refuses more than 200 characters (`MAX_TERM`) as a bad request, finds nothing without asking the provider under the
  minimum (`AutocompleteOptions::min_length`), and answers at most `max_choices` choices as JSON with `no-store` and
  `nosniff`. Their module asks for the choices once the user stops typing for 200 ms, with the page's state, stops the
  search before it and drops an answer to what was typed before; says it searches when the answer is slow, and that
  nothing matches; checks the answer's shape and its number; shows the choices below the field or above it, the parts
  of their labels that match the words typed marked without case or accents, in `<mark>`s made of text; moves the
  active one by the arrows, Page Up and Down and the pointer; chooses by Enter and a click, a choice of several left
  out of the list once chosen; closes the list by Escape before a dialog around it, by Tab and by a press outside;
  takes a chip out by its x, by the keyboard on the x of one choice, and by Backspace in the empty box of several;
  writes the choices into the `<input>` as `[{"id":"7","label":"Ana"}]` and sends its `change`, the box's own events
  going no further; shows again the choices the server took when it refuses a change; and keeps across an update the
  open list, its choices, the active one and what was typed. Without JavaScript the `<input>` is the field
  (`styles/autocomplete.css`). `AutocompleteOptions` is no longer written into the page, the auto-completes' element is
  no longer a widget's (`data-antilia`, `data-antilia-options`, `data-bails-widget`), and the page no longer loads
  Advanced Widgets' `autocomplete.js`. A pick mode, a search box whose value is the text, rows drawn from a template
  and buttons on the rows wait for #351, #352, #353 and #354. The chips are the seventh, an auto-complete of several
  whose choices are in the page: `Chips` writes the auto-complete's markup with `data-written`, and `data-free` unless
  it takes only its suggestions, and its suggestions as the text of `<li>`s in its `<template>`; the auto-complete's
  module searches them itself, in their order, shows them all by ArrowDown in the empty box, puts what was typed first
  where other values go, which Enter or a comma takes, sends no form by Enter with what was typed, and writes the values
  into the `<input>` as `["red","blue"]`. `Chips::max_values` (50 by default) bounds the values the field takes, and
  `MultiAutocomplete::max_values` the choices, refused past it with `antilia-autocomplete-too-many` before any is
  converted or looked up, and the browser adds no more; a value of chips longer than 200 characters (`MAX_VALUE`) is
  `too-long`. The values a field of several is sent are made unique in one pass, not in a number of steps that grows as
  their square. The page no longer loads Advanced Widgets' `chips.js`, nor the two chunks only it imported. The date
  pickers are the eighth: `DatePicker` writes, after the `<input>` the form sends, of `type="date"` or `datetime-local`,
  with the same `min` and `max` the server takes, a box that shows the date as the page's language writes it, which has
  no name, so a form never sends it; the button that opens the calendar; the calendar, a `dialog` that is `aria-modal`,
  hidden, with its header, whose title is `aria-live`, its body, empty, for a time its clock, of 12 or 24 hours and the
  minutes' step, and its buttons Today or Now, Clear and Close; and a `<template>` of the grid, the months and the
  years, with the names of the months and the days as the text of `<li>`s, from the widgets' texts. The first day of the
  week and the clock of 12 hours are the region's of the request's locale, `cx.locale()`, as
  `Language::first_day_of_week` and `Language::uses_12_hours` tell (#375): a Spanish page opened from a browser that
  asks for es-PA starts its weeks on Sunday, with a clock of 12 hours, as Panama does. `DatePickerOptions::locale`
  overrides it, and fails the page when it is no language tag. Its module draws the six weeks of a month from the
  template, and follows the ARIA date picker dialog: the button or Alt+ArrowDown opens it on the day chosen, else today,
  else the first day the field takes; the arrows, Home and End, Page Up and Down, with Shift by a year, move the focus;
  Enter and Space choose; Escape closes it back to the box; Tab and Shift+Tab stay in it; its title shows the months of
  a year, then twelve years; the days out of the range are not chosen, nor is Today. A picker of a time keeps the
  calendar open as a day is chosen, for its clock. The module reads what is typed into the box as the language writes a
  date, Enter that reads it sending no form; writes the date into the `<input>` as ISO text and sends its `change`, the
  box's and the clock's own events going no further; counts the days without `Date`, but for today, and with no time
  zone; shows again the date the server took when it refuses a change; and keeps across an update the open calendar, its
  view and its day. The server takes only strict ISO text, of a year from 0001 to 9999, at most 32 bytes (`MAX_INPUT`),
  and refuses a date before `DatePicker::min` or after `DatePicker::max` (`DatePickerOptions::min` and `max` too) with
  `antilia-datepicker-too-early` and `antilia-datepicker-too-late`, the date written as the page's language does, never
  moving it into the range; a day alone is the whole day as the last of a time. Without JavaScript the `<input>` is the
  browser's own (`styles/date-picker.css`). `DatePickerOptions` is no longer written into the page, the date pickers'
  element is no longer a widget's (`data-antilia`, `data-antilia-options`, `data-bails-widget`), and the page no longer
  loads Advanced Widgets' `date-picker.js`, nor the chunk only it imported. A field of a time of day alone and one of a
  moment in a time zone wait for #370 and #371. The buttons that copy are the ninth: `Clipboard` writes on its element,
  a `<button>` or another that holds a body, the text in `data-antilia-copy`, `data-antilia-copy-on="dblclick"` when a
  double click copies, the words screen readers read once it is copied in `data-antilia-copied`
  (`ClipboardOptions::copied`, else `antilia-clipboard-copied` in the page's language, «Copied») and the look's classes
  of the button in `data-antilia-host-class`; after its body, a `<template>` of the check mark and of the status that
  tells it. Its module, one listener on the document, reads the text as the button is clicked, never before, so a
  button an Ajax update changed copies the new text; writes it with `navigator.clipboard.writeText`, and where that is
  missing or refused, through a hidden `<textarea>` and `document.execCommand('copy')`, which gives the focus back to
  the button; shows the check mark in the label's place for a second and a half; and writes the words with
  `textContent` into a `role="status"` region the page has from its start, so screen readers read the first copy too.
  Without JavaScript the button, which could copy nothing, is hidden (`styles/clipboard.css`). `ClipboardOptions` is no
  longer written into the page, the button's element is no longer a widget's (`data-antilia`, `data-antilia-options`,
  `data-bails-widget`), and the page no longer loads Advanced Widgets' `clipboard.js`. The upload fields are the tenth:
  `UploadField` writes, after its grant's hidden input, the file input the form sends its files whole with when the
  module does not run; the picker, with its drop zone and its button; the question it asks of the uploads left
  unfinished, hidden; the toolbar; the list of the uploads it holds finished, each one's name as text and its hidden
  input inside its item; a `role="status"` region; and a `<template>` of an item, of the question's parts, and of its
  texts and the server's refusals in the page's language, as the text of `<li>`s. Its element says the rest
  (`data-antilia-upload`, the endpoint, `data-max-files`, `data-max-size`, `data-chunk-size`, `data-place` and the
  look's classes of the states), and the uploader carries `data-bails-widget`, the hash of what the server drew, so an
  update leaves it alone while that stays the same, and draws it anew once it changes, as after a refused submit, with
  the uploads it keeps. Its module takes the file input over, empties it once its files are taken, so the form never
  sends them whole as well, and takes the files dropped on the zone; fails, before a byte goes, a file larger than the
  field takes or past the files it holds, and leaves out one of a type it does not take; sends the others over tus,
  three at once, in pieces, with the request token, only to an address of the page's origin under the endpoint; shows
  each one's progress, rate and time left; pauses, asking the server how far it got, resumes from there, cancels and
  removes, which deletes the upload on the server; tries a piece the connection or the server failed again after 1, 2, 4
  seconds and so on, up to 30, six times, then fails it, which "Resume all" starts anew; waits while the browser is
  offline, and asks once it is back; starts anew, once, an upload the server lost; and keeps in `localStorage`, per
  field, at most twenty, until the server forgets them, the address and the file's name, size, type and date of each
  upload not finished, never the grant nor the request token. After a reload it asks the server how far each got, shows
  only those this session still has, so a shared browser shows nothing of another's after a logout, and offers to
  continue them, their files chosen again, or to discard them. The texts' placeholders are filled in one pass, and the
  names written with `textContent`. Without JavaScript the file input shows and the form sends the files whole, with
  the same checks (`styles/uploader.css`). The field's element is no longer a widget's (`data-antilia`,
  `data-antilia-options`), and the page no longer loads Advanced Widgets' `uploader.js`, nor the chunk only it
  imported. The album's form, refused, is updated by Ajax with its messages, so the uploads still going go on, and its
  theme links update the page again, which #140 had broken; its `<body>` is in the look chosen on the examples' site as
  well as in its theme, since a look's colors follow the theme only on an element in both, which had left daisyUI's
  buttons of the uploader dark on dark.
- **Themes** (#223): the twelve themes of Advanced Widgets, from its default orange to dark and Bootstrap's two, and
  the browser's, light or dark as the user's system prefers. A component takes one on its element with
  `.theme(model)`, which writes its classes, and Bootstrap's `data-bs-theme` for the Bootstrap ones; an application
  adds its own with `Theme::custom`; `ThemeChoice` is the drop-down that changes it by Ajax, with each theme's label in
  the widgets' languages, as on the booking example. `Theme` takes the place of `Look`, which had light, dark and the
  browser's: `Look::Light` is `Theme::DEFAULT`.
- **Looks** (#223): the looks of Advanced Widgets, Antilia's own, Bootstrap's and daisyUI's, and looks made of others
  aspect by aspect, which give the widgets' parts the framework's classes, `btn btn-primary`. A component takes one on
  its element with `.look(model)`, which chains with `.theme(model)`; `Themed`, which `.theme` gave, is now `Styled`.
  `LookChoice` changes it by Ajax. The parts the server writes, the notifications', the tabs', the menu's, the CRUD
  panel's, the wizard's, the dialog's and the data table's, take the widget's own `.look(model)`, else the look of the
  nearest component around it in one, which gives it to those inside it (`Component::provide`), else the
  application's, from the request (`WidgetsExt::default_look`), else Antilia's, as the widgets the browser draws take
  the one of the element around them (#301); `Look::around` gives it to a component of the application's own. It
  holds in an Ajax update of a widget alone, and a component whose look changed by Ajax renders again with every
  widget inside it in the new one (#104). A widget with a `.look(model)` of its own asks for the style sheets that
  bridge that look to the widgets, as a component in a look does (#317).
  The examples' site bar gives the look of its cookie, read only from the fixed list of looks, Antilia's for any other
  value. Without a look anywhere, the parts are written as before. `Styled::brings` asks for
  the framework's own style sheet before the others; the booking example offers every theme and look, and loads
  Bootstrap's or daisyUI's sheet, served from `examples/frameworks`, only while its theme or look needs it.
  `antilia_widgets::bootstrap_mode` gives the `data-bs-theme` a theme and a look call for, for a component that writes
  it on an element of its own, as the examples' bar does on `<html>` (#222).
- **Theme editor** (#231): `antilia_widgets::theme_editor::ThemeEditor`, Advanced Widgets' theme editor as a plain
  component rendered on the server, with no script of its own: it starts from a built-in theme, light or dark, and
  changes each of its colors with an `<input type="color">` and a text field, which take only what a strict grammar of
  CSS colors (`#rgb` to `#rrggbbaa`, `rgb()`, `hsl()`, `transparent`) and of shadows reads, a value out of range
  refused, not clamped, so nothing typed reaches a style sheet. The theme being edited is the editor's own resource, a
  style sheet named after the theme's version, linked with the page's nonce, never an inline style; its preview is the
  application's own panel under it. It warns of text whose contrast is below WCAG's 4.5:1, and gives the theme's CSS
  and the Rust of its `Theme::custom` to read and to download. The theme stays in the page's state, never in a cookie.
  Its texts are in the widgets' four languages; without the client, «Apply» and «Start again» post its forms.
- **Widget texts from the request** (#224): `Widget::localize` fills in the options a `WidgetComponent` read from the
  page state what comes from the request, such as a text in the page's language. A copy button tells screen readers
  `antilia-clipboard-copied` («Copied», «Copiado», «Copié», «Kopiert») unless its options say otherwise, and a
  template words it its own way as any text; without texts, the browser side says `Copied`.
- **Examples**: counter, guestbook, coupons, people, contacts, booking, account, album, claims, tasks, notes, crud,
  themes, the theme editor (#231), and lifecycle, whose journal is each of the application's listeners (#181): its
  page shows what they heard of the request that rendered it, in order, the sessions kept, what the pages counted and
  the last requests, and its server logs a line for each request.
  Every example speaks English, Spanish, French and German (#224), and the examples' layout leaves `<html lang>` to
  Bails (#252); the site's tests check that each has the same texts in each language, and that its page carries the
  language it was asked in.
  `deploy/site` serves them, but lifecycle, which logs every request, in one process, each at a host of its own, each
  visitor with a copy of its own of their data (#175). `deploy/` puts it online beside Advanced Widgets' demo site,
  behind its Caddy. The tasks are on it too (#200): a `tasks::Board::apart(id)` pushes to a topic of its own,
  `tasks.<id>`, which its pages read from the board of their request, so the site gives each visitor a board whose
  pushes reach that visitor's pages alone, of 50 tasks at most, of 100 characters at most each, and its pages 4
  connections a session and 256 in all. So are the album and the claims (#200): an `album::Folder` and a
  `claims::Folder`, with a limit of bytes past which a file is not kept and the page says why, come from the request
  when it brings one, so the site gives each visitor a folder of its own, 40 MiB and 30 MiB at most, 8 of them each
  and 4 more of visitors gone whose requests still run, deleted with the visitor; the album's pieces 96 MiB at most
  in all, and 4 forms with files at once each. The files are on a volume, emptied at every start, and never served;
  `deploy/README.md` says the most they take on disk.
  The site looks like Advanced Widgets' own (#222): the index shows every example by category, with a preview of each
  in a light and a dark theme, and on top of every example a bar, `examples/site-bar`, leads back to the index and
  chooses the theme and the look of the whole site. The choice is kept for 180 days in the cookie `bails-look`,
  `<theme>.<look>` from fixed lists, `HttpOnly`, `Secure`, `SameSite=Lax`, on the domain of the deployment's
  `BAILS_SITE_DOMAIN`, never the request's host; examples that choose their own, booking, coupons and the notebook,
  start from it and keep theirs. The bar and the index choose the language too (#224), one of English, Spanish,
  French and German, kept in the cookie `bails-lang` with the same rules and domain as `bails-look`, so a language
  chosen anywhere on the site holds on every example; the index and the bar speak the four languages, and the bar's
  texts are added to an application's with `site_bar_texts`. The index's `POST /choose` refuses a request from another
  site, by its `Sec-Fetch-Site` or its `Origin`, with `403`.

### Breaking changes

Changes to interfaces that were on `main` before this release, for applications that followed it:

- `ResourceContext::body` gives the body borrowed from the context, `&Bytes`, no longer for the context's whole
  lifetime (#178); it is empty for a `GET` or a `HEAD`, whose body is no longer read, and for a resource that streams
  its body.
- A request's body past a limit is an error of kind `ErrorKind::TooLarge`, no longer `BadRequest`; its status is
  still `413` (#178).
- `FilePart::session_key` gives an `Option<&SessionKey>` (#178): a resource that takes files from anyone may have no
  session; a form's submit always has one.
- A component's element carries its markup id only where it is needed (#140), no longer always: a label, a
  container, a list's row, a link or a button that a handler adds to an Ajax answer or focuses, or that an attribute
  points at by its id, gets `.with_markup_id()`. In development, an update or a focus of one without it is an error
  that names its path, its type and its place in its template, and the tester fails on an `aria-*` or `for` attribute
  that points at a component's id no element has. `RenderContext::markup_id` asked for before the component's tag
  writes the id on it.
- An event whose handler leaves the page's state as it was and tells nothing, on a page that shows no message, saves no
  version (#218): the store keeps the one it came from. `PageListener::saved` is not told of it,
  `PageListener::event_handled` names the version it came from, and the page's URL keeps its state token, as the debug
  bar its version's number. A store of the application's own that wraps another forwards `StateStore::keep` to it, or
  such events save versions as before.
- The renders' table of the SQL store, `bails_render`, has a column more, `kept BIGINT` (#218): a table made before
  takes it with `ALTER TABLE bails_render ADD COLUMN kept BIGINT`. The Redis store names a page's spent renders by
  their ids in 16 hexadecimal digits, no longer in decimal, and keeps a hash `…:<instance>:spent` beside them: a
  render spent before the upgrade is not found after it, and its event runs once more at most. A render's id carries
  when it was made (#218): one an older version of Bails made, whose id is all random, is refused as expired, as it
  reads as made further than the state's time to live from now, and its page reloads.
- The request token and the links' keys are written in a new form (#210), and only that form is taken: a page
  rendered before the upgrade gets `403` at its next event or link, which the client shows as an error, and is loaded
  again for new ones. `bails_test::without_answer_bytes` takes out of a page what each answer draws anew, for tests
  that compare two answers of one version; a test that read the request token or a link's key as the same over a
  session's answers reads each answer's own.

- A redirect to another site's URL, written whole, goes only to an origin of `AppBuilder::redirect_origins` (#374):
  a request listener's `Mapped::Redirect`, `Mapped::Intercept` or `Mapped::Answer`, the fallback's, a resource's
  `Answer::redirect` or a `3xx` whose `Location` it set, a `redirect` an Ajax listener sets, and a push's,
  `Push::redirect`. An application that sends the browser to another site through them lists its origin, and one that
  redirects to its own origin written whole, `https://shop.example/orders`, lists that too, or writes the path:
  `App::builder().redirect_origins(["https://pay.example"])`. A push to an unlisted origin is now dropped, with an
  error in the log, and such a redirect is an `Internal` error, where both went before.
- `AttributeValue::into_attribute`, which an attribute behavior's value implements, takes the render context and
  gives a `Result` (#243): `fn into_attribute(self, cx: &RenderContext<'_>) -> Result<Option<String>>`, so a `Text`
  is formatted in the page's language. A value of the application's own returns `Ok(…)` of what it returned.
  `Label` shows a value with `LabelValue`, which every `Display` has, so a label of a value it showed before shows it
  as it did.
- `Clipboard` is a component of its own, no longer a `Widget` (#229): `Clipboard::new(options)` in place of
  `WidgetComponent::<Clipboard, _>::new(options)`, and `Clipboard::copying` gives a `Clipboard`, no longer a
  `WidgetComponent`. Its element holds the check mark, so it is a `<button>` or another element with a body, never an
  `<input>`, which fails the page. It carries `data-antilia-copy`, `data-antilia-copy-on`, `data-antilia-copied` and
  `data-antilia-host-class` in place of `data-antilia="clipboard"`, `data-antilia-options` and `data-bails-widget`, and
  a `<template>` after its body: a style sheet or a script of the application's own that found the buttons by
  `[data-antilia="clipboard"]` finds them by `[data-antilia-copy]`. Without JavaScript the button is hidden.
- The upload field is a component of its own, rendered on the server (#229): `UploaderOptions` and the `Uploader` widget
  are gone, and its element carries `data-antilia-upload` and the parts of the uploader in place of
  `data-antilia="uploader"`, `data-antilia-options` and `data-bails-widget`: a style sheet or a script of the
  application's own that found it by `[data-antilia="uploader"]` finds it by `[data-antilia-upload]`. The header the tus
  server's refusals carry their text's key in is `Antilia-Upload-Error`, no longer `Wicket-Upload-Error`. The uploads a
  browser remembers from before are no longer offered again: they were kept under another key. The texts
  `antilia-uploader-ready`, `antilia-uploader-start`, `antilia-picker-chosen`, `antilia-picker-too-large`,
  `antilia-picker-too-many`, `antilia-picker-too-much` and `antilia-picker-remove`, which nothing shows any more, are
  gone.

- A `TextField` takes at most 4 096 characters and a `TextArea` 16 384 by default, and both write a `maxlength`
  (#379): a field that takes more, as a hidden field of a long token or a text area of a long article, says so with
  `.max_length(n)`, and its page a larger `AppBuilder::state_limit` when the text goes into the state. A field of the
  application's own that wraps another forwards `Field::max_length` to it, as it forwards `update`. A message's
  `$input` shows at most the first 256 characters of the input, then `…`.
- A `ListView` is a component only when its keys are `'static` (#294), as a list in a page's tree always was: one whose
  keys borrow, used through a component of the application's own that is not `'static`, owns its keys instead.

- A template's comment written `<!-->` or `<!--->`, or holding `--!>`, does not compile (#322), whatever the template
  does with its comments: a browser ends the comment there and shows what follows, where Bails read on to the next
  `-->`, so a `bails:id` in what the browser shows was hidden from the template. An empty comment is `<!---->`, and a
  comment ends with `-->`. `bails_template::template::read_with` and `layouts::Read::new` take `Settings`, the white
  space and the comments, and `Read::settings` holds what `Read::whitespace` held.

- `ComponentExt::on_initialize`, `on_remove` and `on_readded`, and the methods of `Decorated` of the same names, give a
  `Decorated<S, C, true>` (#842): its type says it holds presence hooks, so a list whose rows hold none is not walked
  for them. `Decorated<S, C>` is one without; code that names the type of one with hooks writes `true`.

- A file named as minified next to an asset's, `cart.min.js` beside `cart.js` or `look.min.css` beside `look.css`,
  is compiled in as the asset's minified form (#323), and served in its place in `Mode::Production`: an application
  whose tree holds such files serves them from now on. They are the application's to keep in step with their sources,
  as its bundler's build does; delete one that is stale, or set `AppBuilder::minifying(false)`. One outside the
  crate's directory, as through a symbolic link, no longer compiles.

### Known limitations

- Rendering escapes HTML slowly (#141).
- A submit of a form leaves the forms inside it out (#163).
- Not there yet: links to a page by its type (#159), fields bound to a getter and a setter (#69).
- What is pushed to an open page reaches it after the access rule took the right away, until the page reloads or its
  session ends (#297).
- The tokens Bails gives the pages, as the download tickets, have no formats of their own yet, though servers of two
  versions read them in a rolling deploy (#281).
- Morphing moves an element with `insertBefore`, so a moved iframe loads again and a moved box scrolls to the top
  (#855); an update takes the `open` of a `<details>` the user opened and of a modal `<dialog>` (#856); rows without
  ids, such as a `ListView`'s, are matched by their place (#857); a radio button the user chose while the answer was on
  its way gives way to the update's (#858); and a focused field keeps its text against the answer of its own submit
  (#859). `docs/updates.md` lists them.
- Renders of one page that two servers make in the same millisecond share an id with a chance of 1 in 2²⁰ for each
  pair: the second's event is taken for a double submit of the first, and goes to what the first's made (#390).

The numbers in the issues are those of [the repository's issues](https://github.com/reiern70/bails/issues).
