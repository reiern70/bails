<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/logo/bails-horizontal-dark.svg">
    <img alt="Bails" src="docs/logo/bails-horizontal.svg" height="72">
  </picture>
</h1>

Bails is a server-side component framework for Rust, built on the ideas of [Apache Wicket](https://wicket.apache.org).
It is for developers who know Wicket, JSF or Phoenix LiveView and move to Rust, for teams building back offices and
internal tools in Rust without a JavaScript front end, and for htmx users who want components, form validation and tests
on top of their server-rendered pages. What sets it apart: plain HTML templates checked at compile time, pages that keep
their state without holding a socket open, forms with conversion and validation, Ajax that updates single components
over plain HTTP, a headless tester, and no inline JavaScript, so pages work under a strict Content Security Policy.
[Who Bails is for](docs/audience.md) says more, and what of it works today. [Bails for Wicket
developers](docs/for-wicket-developers.md) maps each Wicket idea to Bails, and [Bails and Apache
Wicket](docs/comparison.md) compares the two, with where Bails is worse. [Reusing
components](docs/reusing-components.md) shows how a ready-made panel or component is changed in part, and [Moving a
Wicket application to Bails](docs/migrating-from-wicket.md) how the two run side by side while pages move. [Converting a
Wicket application, step by step](docs/converting-an-application.md) converts a small one whole.

## What is here

Three products, each built on the one before:

| | What it is | Where |
|---|---|---|
| **Bails** | The framework: pages, components, forms, Ajax, sessions and server push, for web applications written in Rust | [`crates/bails`](crates/bails/), and the rest of this page |
| **Antilia Widgets** | The set of widgets for Bails: data table, dialogs, tabs, wizard, menu, date pickers, drop-downs, auto-completes, chips, uploads, notifications, and a panel that lists and edits records | [`crates/antilia-widgets`](crates/antilia-widgets/README.md); [see them online](https://bails.antiliacode.com) |
| **Crudifier** | The generator of admin applications: give it a PostgreSQL, MySQL, MariaDB or SQLite database and it writes the application that manages its tables, with sign-in, roles and an audit log, as code you own | [**What it does, and how to run it**](crates/bails-crudifier/README.md) |

You can use Bails alone, Bails with the widgets, or start from an application that Crudifier wrote.

Around them:

- **Servers**: Bails runs on Axum (`bails-axum`), actix-web (`bails-actix`), Poem (`bails-poem`), Rocket
  (`bails-rocket`) and Salvo (`bails-salvo`), and on Hyper, AWS Lambda and Cloudflare Workers without an adapter
  ([Servers](#servers)).
- **Storage**: pages and sessions in memory, in SQLite, PostgreSQL, MySQL or MariaDB
  ([`bails-sqlx`](crates/bails-sqlx/README.md)) or in Redis ([`bails-redis`](crates/bails-redis/README.md)).
- **Tests**: [`bails-test`](crates/bails-test/README.md) drives an application as a browser does, without a browser.
- **Examples**: [`examples/`](examples/), small applications to run and read, and the showcase of the widgets.

The crates are on [crates.io](https://crates.io/crates/bails) at version 0.2.0, with their documentation on
[docs.rs](https://docs.rs/bails). A new application served by Axum, tested with the tester, starts with:

```sh
cargo add bails bails-axum axum
cargo add serde --features derive
cargo add tokio --features macros,net,rt-multi-thread
cargo add --dev bails-test
```

The [tutorial](docs/tutorial.md) goes on from there, from a first page to a small CRUD application on SQLite, and
[the guide](docs/README.md) has the rest, by where you come from. `mdbook serve --open` shows it as one site, with a
search ([mdBook](https://rust-lang.github.io/mdBook/), 0.5.4).

`main` may be ahead of the released version; [the changelog](CHANGELOG.md) says what is not released yet. To use it,
depend on the repository: `bails = { git = "https://github.com/reiern70/bails" }`, and the same for each other crate of Bails.

The examples run online: <https://bails.antiliacode.com> is the showcase of the widgets, and links the other
examples, each at a host of its own (<https://people.bails.antiliacode.com>, …).

## The ideas

Bails is not a port of Wicket. It keeps the ideas that work well in Rust and drops the machinery that does not.

Kept:

- Plain HTML templates. The markup holds only `bails:id` attributes, no logic. Templates are read at compile time, and
  the build fails when the code and the template disagree.
- Typed, reusable components: panels, lists, links, forms and behaviors.
- The form pipeline: convert, validate, then update the model, with errors kept per field.
- Ajax that re-renders components by id, over plain HTTP.
- Listeners of every Ajax answer, registered once for the whole application (`AppBuilder::ajax_request_listener`,
  after Wicket's `AjaxRequestTarget.IListener`): they see the components an answer updates and add others, such as the
  page's feedback panel, and calls. In the browser, the client publishes the moments of every Ajax call, the elements
  an update adds and takes out, and the page's connection, as Wicket's topics, with Wicket's names and strings
  (`Bails.Event.subscribe('/ajax/call/failure', …)`), and an element runs the handlers of the Ajax call listeners it
  names (`.ajax_call_listener("confirm-delete")`, `Bails.ajaxCallListener(…)`), as Wicket's `AjaxCallListener`.
- The attributes of every Ajax call, as Wicket's `AjaxRequestAttributes`, per component (`.ajax_attributes("input",
  AjaxAttributes::new().debounce(…))`) and for the whole application (`update_ajax_attributes`): channels, throttles
  and debounces, the browser's default action, propagation, a timeout and a child selector.
- A headless tester that drives pages the way a browser does.
- Texts looked up by component path, with one bundle per language.
- Bookmarkable pages with typed parameters.
- Markup inheritance: a page's template extends a layout (`<bails:extend>`, `<bails:child/>`), and templates add to the
  page's head (`<bails:head>`), merged at compile time. [Layouts](docs/layouts.md) shows it beside composition.
- Fragments: markup written inside a template (`<bails:fragment name="edit">`), rendered by a component the code puts
  in a slot, one fragment or another as the state says, checked at compile time as a panel.
- Enclosures: markup around a component (`<bails:enclosure child="phone">`, or `bails:enclosure="phone"` on an
  element), shown only while the component is visible, also when Ajax updates the component alone.

Dropped:

- Serialized component trees. A page's state is a plain `serde` struct, and the components are rebuilt from it on every
  request. Only the state is stored.
- Reflection (`PropertyModel`). Components bind to the state through lenses.
- Parent pointers and a long-lived mutable tree. The tree lives for one request.
- Markup inheritance through class hierarchies: the macro merges a template with its layouts at compile time instead,
  and the layouts' components are a typed field of the page's.
- The attach/detach lifecycle.

## Design

- The core is a `tower::Service` over the `http` crate's types. `bails-axum` mounts it in
  [Axum](https://github.com/tokio-rs/axum), and other adapters in [actix-web](https://actix.rs),
  [Poem](https://github.com/poem-web/poem), [Rocket](https://rocket.rs) and [Salvo](https://salvo.rs); Hyper, AWS
  Lambda and Cloudflare Workers serve it without an adapter crate ([Servers](#servers)).
- Storing state is a trait, `StateStore`: in memory, signed (and optionally encrypted) in the page itself, in a SQL
  database (SQLite, PostgreSQL, MySQL and MariaDB), or in Redis, with an optional cache in the server's memory in front
  that writes through (`CachedStore`). Small state makes running several servers behind one load balancer easy, and
  what is stored has a format, so servers of two versions share it while one is deployed
  ([docs/hosting.md](docs/hosting.md)).
- No page lock: each render's events count once, by a signed render id the server spends before the handler runs, so
  a double submit goes where the first went, and the versions that two tabs make never overwrite each other. With
  the state in the page and several servers without sticky sessions, the servers spend the renders in a set they
  share, in Redis or a SQL database, which gets only marks and sealed notes.
- A user's session keeps a `serde` struct of the application's own, such as the logged-in user, and the language the
  user chose, in a `SessionStore` of the same kinds: in memory, sealed into a cookie, in a SQL database or in Redis.
  It gets a new id at login, and ends at logout or after its idle and absolute timeouts.
- The browser talks to the server over plain HTTP by default. The server pushes to pages over server-sent events, with
  the same update protocol, through a bus the servers share. An application can take WebSockets too, over which its
  pages get their pushes and send their events, answered in the same protocol; where a socket does not open, they keep
  to server-sent events and Ajax.
- A small JavaScript client, which the application serves itself, applies the updates: a request queue, DOM morphing
  that keeps focus and input ([how an Ajax answer updates the page](docs/updates.md)), a veil, and a guard against
  double submits. It needs no inline JavaScript, so pages work under a strict Content Security Policy.

## Crates

- `bails`: components, pages, state, requests.
- `bails-macros`: the compile-time template, asset and lens macros.
- `bails-template`: the template reader the macros use at compile time, and `bails` again in development.
- `bails-axum`: the Axum adapter.
- `bails-actix`, `bails-poem`, `bails-rocket` and `bails-salvo`: the adapters for actix-web (#679), Poem (#680), Rocket
  (#682) and Salvo (#681).
- `bails-test`: the headless tester, and the test suite every state store passes.
- `bails-sqlx`: the state store in a SQL database, through `sqlx`: SQLite, PostgreSQL, and MySQL and MariaDB, a feature
  each; and an application's records in a table of SQLite or PostgreSQL, which a screen lists and edits (#155).
- `bails-redis`: the state and session store in Redis, on one node or a cluster, and the bus that carries what the
  servers push to the pages between them.
- `bails-browser-tests`: the JavaScript client's tests in a real Chrome or Chromium, not published.

On top of the core, and apart from it:

- `antilia-widgets`, Antilia Widgets for Rust (#225): the components of Advanced Widgets on Bails pages, rendered on
  the server in their markup and look, with small modules of the crate's own in the browser (#229), and their texts in
  English, German, Spanish and French. The core crates never depend on it nor name it; CI checks that they do not
  (`scripts/check-layers.sh`).
- `bails-crudifier`: Crudifier, the command `cargo bails admin`, which writes the admin application of a database.
- `bails-convert`: the command `cargo bails-convert`, which converts the templates and the texts of a Wicket
  application and writes a skeleton of its pages ([its README](crates/bails-convert/README.md)).

The JavaScript client's TypeScript sources and tests are in [`client/`](client/). Its build is committed as
`crates/bails/assets/client.js`, so building Bails needs no Node. The same holds for the browser side of the widgets,
in [`widgets/`](widgets/), whose build is committed in `crates/antilia-widgets/assets/`.

The minimum supported Rust version is 1.88 (edition 2024); CI builds on it. `bails-actix` needs 1.89,
`bails-rocket` 1.95, and `bails-sqlx` and `bails-crudifier` 1.94, as `sqlx` does. So does what uses them: the applications
Crudifier writes, `antilia-widgets` with its feature `sqlx`, which is off by default, and here the showcase, the guide's
examples and the examples' site.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The database store builds its drivers only with its features. CI tests it on SQLite; its tests on PostgreSQL, MySQL and
MariaDB need Docker, and run only with the feature `containers`:

```sh
cargo test -p bails-sqlx --features sqlite,postgres,mysql
cargo test -p bails-sqlx --features sqlite,containers --test containers
```

The Redis store's and bus's tests need a Redis server: the one `BAILS_REDIS_URL` names, as in CI, or one in Docker with the
feature `containers`. Without either they are ignored.

```sh
BAILS_REDIS_URL=redis://127.0.0.1:6379 cargo test -p bails-redis -- --include-ignored
cargo test -p bails-redis --features containers
```

The client needs Node 24:

```sh
cd client
npm ci
npm run check   # types
npm test        # its tests, and that the committed build is the build of the sources
npm run build   # after a change to its sources
```

The widgets' style sheets are Bails' own, in `crates/antilia-widgets/assets/`; their modules are built from
`widgets/src/` (see [`widgets/README.md`](widgets/README.md)).

The client's tests in a browser need Chrome or Chromium, found on the `PATH` or at the path in `CHROME`, so the plain
`cargo test --workspace` leaves them out (`#[ignore]`). They drive the client, headless, against Bails pages, the
examples' among them, and against the protocol's fixtures:

```sh
cargo test -p bails-browser-tests -- --ignored
```

## Status

The first version of Bails, 0.1.0, was published on crates.io on 2026-12-23, and 0.2.0 is the current one. Bails is young: 0.x versions may change
interfaces in a minor version, and [the changelog](CHANGELOG.md) says what changed. Axum is the server Bails is built
and tested with first; [the other servers](#servers) have adapters or examples of their own.

What works on `main`:

- **Templates** read at compile time (`#[template]`), which extend layouts and add to the page's head
  (`<bails:extend>`, `<bails:head>`, [docs/layouts.md](docs/layouts.md)), with texts in them
  (`<bails:message key="title">`) and in their attributes (`bails:message-placeholder="hint"`), fragments a component renders in the slot the code chooses
  (`<bails:fragment>`), and enclosures shown while the component inside them is (`<bails:enclosure>`).
- **Components**: labels, containers, links, lists, repeating views (`RepeatingView`), panels, visibility and attribute
  behaviors, and the scripts and style sheets a component needs (`Component::head`), written once into the page's head
  and loaded by the client before the Ajax answer that brings them is applied. A component gives values to the
  components inside it (`Component::provide`), which read the nearest one of a type (`cx.given::<Unit>()`), in a
  component's Ajax update as in its page, and in the handlers of its events and resources.
- **Models and lenses** into the page state (`lens!(Order => lines[key].quantity)`).
- **The page state and its stores**: in memory, sealed into the page, in a SQL database, or in Redis; and pages with
  data loaded for each request and never stored (`DataPage`, after Wicket's `LoadableDetachableModel`).
- **The application as a `tower` service**, which `bails-axum` mounts in an Axum router behind tower middleware: pages
  mounted at URLs with typed parameters, which can follow the page's state (`Page::params`: a chosen tab in the address
  bar), events by `POST` with post/redirect/get, expired pages and error pages, a page a second tab shows sent to
  the home page (`AppBuilder::duplicate_tabs`), and an application under a path of the site, `/shop`, next to others
  on one host (`AppBuilder::base_path`).
- **Ajax**: answers that update just the components a handler adds, each named by its `Handle` (`cx.add(&count)`:
  [which component a handler names](docs/updates.md#which-component-a-handler-names)), Ajax behaviors on any component
  (`.on("change", …)`), the application's listeners of every Ajax answer, which add components and calls to
  it (`.ajax_request_listener(…)`), and calls of the functions the page's scripts registered, made by the Ajax answer
  or, kept in the session, by the next page the browser loads (`cx.call_on_next_page`). The JavaScript client sends the
  pages' events and applies the answers, tested in a real browser; without it, links and forms still work, and a
  `<noscript>` notice at the top of every page warns that parts of it may not, which an application built on page
  loads alone turns off (`AppBuilder::noscript_notice(false)`). It
  publishes the moments of every call, the elements an update adds and takes out, and the page's connection as topics
  with Wicket's names, which the page's scripts subscribe to (`Bails.Event.subscribe`), and runs the handlers of the
  Ajax call listeners an element names (`.ajax_call_listener(…)`). Each call has Wicket's Ajax attributes, set by its
  component or by the application's listeners: channels, throttles and debounces, prevent default, propagation, a
  timeout, a child selector, extra and dynamic parameters, which handlers read typed, and a busy indicator; timers,
  which update a component at an interval; what the browser tells of itself, kept in the session
  (`.on_client_info(…)`); and calls made before an answer's updates (`cx.prepend_call`) (#186).
- **Announcements** between the components of a page, as Wicket's events: a handler announces a value of a type of
  the application's (`cx.announce(Saved { … })`), and the components that listen for that type
  (`.on_announce(|saved: &Saved, state, cx| …)`), the page's root and the application hear it in the same request,
  in a fixed order, and update themselves, without either knowing the other.
- **Resources** mounted beside the pages (files, downloads and JSON at URLs of their own, answered with `304` to a
  conditional `GET`), and resources of a component, at URLs that answer from the page's state (a table's rows as JSON,
  an export, an upload). An Ajax handler hands the browser a file without leaving the page, the component hearing
  how it went (`cx.download`, `.on_downloaded(…)`, `.on_download_failed(…)`), at a URL good for one use, in a blob, a
  hidden frame, a new window or the same window; without the client, the event's answer is the file.
- **Data**: data providers that read a table's rows a page at a time, sorted and filtered, for each request
  (`bails::data::DataProvider`), and the data table rendered on the server from such a provider
  (`bails::table::DataTable`, after Wicket's), with headers that sort, a navigator and a filter row, by Ajax or by
  post/redirect/get; and records a screen also writes, each at the version it was read at (`bails::data::CrudProvider`), in
  memory or in a table of SQLite or PostgreSQL (`bails-sqlx`), which the components find in each request
  (`bails::data::InRequest`).
- **Texts** in [Fluent](https://projectfluent.org) bundles, the application's and each template's, one per language,
  looked up by component path in the language the user chose or the request's `Accept-Language` asks for, by
  components (`cx.text("title")`) and by templates, with a check for the tests that every language has the same texts
  and the templates' texts are there (`Texts::check`); labels and attributes of a text with arguments from the state,
  formatted at each render (`Label::text("count", |book| Args::new().with("count", book.len()))`, a `Text`).
- **The session data** (`cx.session::<Visit>()`): kept in memory, sealed into a cookie, in a SQL database or in Redis,
  written only when it changed, with a new id at login (`cx.renew_session()`), ended at logout (`cx.end_session()`) and
  after its timeouts.
- **The current request** from code without a context (`bails::current::request()`), read only, as Wicket's
  `RequestCycle.get()` and `Session.get()`: what the request reached, its language, its session data, the
  application's texts and values, carried by the request's future across threads, and into a spawned task only on
  purpose (`current::scope`).
- **Request listeners** (`AppBuilder::request_listener`), as Wicket's `IRequestCycleListener` and `IExceptionMapper`:
  code around every request, which gives it values and spans as it begins, hears what Bails resolved it to, commits its
  work before anything of it is written, maps its failures to answers of the application's own, and logs how it ended;
  and URL listeners (`AppBuilder::url_listener`), which add to the query of every page's URL before anything is signed
  onto it.
- **Component listeners** (`AppBuilder::component_listener`): hear each visible component rendered, in a page and in
  an Ajax answer, and change the start tag of its element, as a `data-testid` or a class, but what Bails wired on it,
  `id`, the `on…` handlers and `style`; the URLs they write are checked, so none is code.
- **Page listeners** (`AppBuilder::page_listener`): guards that refuse a page before its `init`, a stored version
  before it shows again, or an event before its handler, on every way an event comes, with nothing done and no render
  spent, and hooks that hear a page made, loaded, its event handled, its version saved, its render and its state gone;
  a listener sees the state of the pages it names alone.
- **Session and application listeners** (`AppBuilder::session_listener`, `AppBuilder::application_listener`), as
  Wicket's `ISessionListener` and `IApplicationListener`: a session created, renewed at login, its language changed,
  and its end, once per session across servers, by logout, timeout or eviction, swept by `bails-axum`; and the
  application's start and its stop (`app.stop().await`), within a timeout.
- **Forms** processed in Wicket's order: fields bound to the state through lenses (`TextField`, `TextArea`,
  `CheckBox`, `DropDownChoice`, `RadioChoice`, `CheckBoxMultipleChoice`), radio buttons and check boxes placed freely
  (`RadioGroup`, `CheckGroup`), fields made of other fields (`FieldPanel`), conversion, validation, form validators,
  several buttons and the one Enter presses (`default_button`), feedback messages shown in `FeedbackPanel`s by component
  path, level or predicate, fenced if asked, the input a form refused shown again, by Ajax too when its error handler
  adds the form (`Form::on_error`), fields that convert with the request's context, so a key finds its value in the
  database, a field's change by Ajax taken into the state before its handler runs (`.on_update("change", …)`, or
  `.on_change(…)` as the user types), forms that check their input as the user types without taking it
  (`Form::validating`), forms inside forms, and files.
- **Server push**: components subscribe their page to topics, signed for the page and its session
  (`.on_topic(NOTES, …)`, of a constant with the topic's name and the type of its data), and handlers, background tasks and other servers push updates, calls, messages for the
  page's scripts and topics to fire to the pages of a topic, a session or a page (`cx.push(…)`, `app.pusher()`), over
  server-sent events that the client opens again from the last push it got, or, in an application that takes them
  (`.websockets()`), over WebSockets, which `bails-axum` upgrades, over which the pages send their events too.
- **The headless tester** (`bails-test`), which drives the application in memory as a browser does, with or without
  JavaScript, and asserts what the page shows by component path and what an Ajax answer updated; it fills and submits
  forms (`tester.form("form").fill("name", "Ana").submit_with("save")`) and opens a page's pushes
  (`tester.connect()`, `tester.receive()`).
- **Antilia Widgets for Rust** (`antilia-widgets`), the widgets of Advanced Widgets on top of Bails: dialogs,
  notifications, tabs, a wizard, its data table, and its inputs as form fields: drop-downs, date pickers, chips,
  auto-completes whose choices the server finds as the user types, and a resumable uploader; and a CRUD panel built on
  them, which lists, searches, sorts and pages records, creates and edits one in a dialog with the application's form
  and deletes one after a question ([docs/crud.md](docs/crud.md)).

What Wicket has and Bails does not yet is listed, with its issues, in
[Bails for Wicket developers](docs/for-wicket-developers.md#what-is-still-missing). The Ajax protocol between the
browser and the server is in [docs/ajax-protocol.md](docs/ajax-protocol.md).

A first page, served by Axum:

```sh
cargo run -p bails-axum --example hello
```

Then open <http://127.0.0.1:3000/hello/Ana?times=3>, or download a greeting from the resource at
<http://127.0.0.1:3000/cards/Ana?times=3>. Its link greets once more by Ajax, updating only the greeting.

The [examples](examples/), a counter, a guestbook with a form, coupons with buttons that copy
them, the first widget of Advanced Widgets, a thousand people in its data table and in Bails' own, rendered on the server, contacts added in its dialogs, with
notifications, a booking form with its drop-downs, date pickers, chips and auto-completes, an account's settings in its
tabs, with a wizard that invites to its team, an album whose photos go to the server in pieces that pause and
resume, a repair claim whose photo and attachments go whole with its form, with a bar of how much went, a list of
tasks whose changes the server pushes to every browser open on it, over server-sent events or, with
`BAILS_WEBSOCKETS=1`, WebSockets, a notebook with a menu bar, its drop-downs and submenus, a shop's products in
SQLite in the CRUD panel of the widgets' showcase, a theme editor, and a workshop whose seats are reserved by Ajax
calls with attributes of their own, an indicator and the visitor's time zone, a clock a timer updates, what the visitor's browser
told of itself, and a sign-up form that checks itself as the visitor types, and a journal of what the application's
listeners heard of its requests, pages, components and sessions (#181), show more, each with its tests. Every
one speaks English, Spanish, French and German (#224):

```sh
cargo run --example counter
cargo run --example guestbook
cargo run --example coupons
cargo run --example people
cargo run --example contacts
cargo run --example booking
cargo run --example account
cargo run --example album
cargo run --example claims
cargo run --example tasks
cargo run --example notes
cargo run --example showcase
cargo run --example themes
cargo run --example workshop
cargo run --example lifecycle
```

[`deploy/site`](deploy/site/) serves most of them in one process, each at a host of its own, with an index of them, as
they are online (#175): `cargo run -p bails-site`, then open <http://localhost:3000/>. [`deploy/`](deploy/README.md)
tells how they are put on the instance of Advanced Widgets' demo site, behind its Caddy.

The first version was built in the milestone [0.1 Minimal framework](https://github.com/reiern70/bails/milestone/1),
in the order and the parallel lanes of [#19](https://github.com/reiern70/bails/issues/19); what
makes Bails known is in [#33](https://github.com/reiern70/bails/issues/33). Each issue has its branch,
`issue-<number>-<topic>`.
The shared interfaces (the `Component` trait and its render context, `ComponentPath`, `Model` and `Lens`, `StateStore`,
`Page` and `DataPage`, `DataProvider`, the application's service and the Ajax protocol) change only through a pull
request of their own, merged before the lanes that need the change go on.

## Servers

A Bails application (`bails::App`) is a `tower` service over the `http` crate's types that never fails: it answers
every request with a page, the answer to an event, a resource such as the JavaScript client, or an error page. A
server calls it; besides that, the server gives it Tokio's timer, the peer's address, a task per event, the sweep of
the sessions and, for WebSockets, the upgrade. The adapters do that; Bails' crate documentation lists it under
"Serving it without an adapter".

### Axum

`bails-axum` makes the application the router's fallback, so the router's own routes come first, and Tower
middleware added with `Router::layer` after `bails` wraps the application too. It upgrades the pages' WebSockets when
the application takes them.

```rust
use axum::Router;
use axum::routing::get;
use bails_axum::RouterExt;

let router = Router::new().route("/health", get(|| async { "ok" })).bails(app);
let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
axum::serve(listener, router).await
```

An application built with `.base_path("/shop")` is mounted with `.bails_at_base_path(shop)`, next to others in one
router. `cargo run -p bails-axum --example hello` serves a first page; the examples above all run on Axum.

### actix-web

`bails-actix` (#679) makes the application actix-web's `default_service`, so the application's own routes come first:

```rust
use actix_web::{HttpServer, web};

HttpServer::new(move || {
    actix_web::App::new()
        .route("/health", web::get().to(|| async { "ok" }))
        .default_service(bails_actix::service(app.clone()))
})
.bind("127.0.0.1:3000")?
.run()
.await
```

An application under a base path is mounted with `.service(bails_actix::at_base_path(app))`. Stop the application
with `app.stop().await` once the server stopped. It upgrades WebSockets with `actix-ws`. Two differences from Axum:
actix-web does not cancel a request whose connection dropped, so an event past `detached_events` runs to its end
unless the server has `.on_connect(bails_actix::on_connect)` (#747); and `HttpServer` sends `100 Continue` to a client
that waits for it (`Expect: 100-continue`) before the application sees the request, so that client sends the body of
a request the application then refuses unread. A server built with actix-http's `HttpService` and the services
`bails_actix::continue_on_read` makes sends it only once the body is read, as Hyper does (#746); the crate's
documentation shows it. There is no example yet; the crate's tests in `crates/bails-actix/tests/` show its use.

### Poem

`bails-poem` (#680) mounts the application in a route, at every path the route has nothing at:

```rust
use bails_poem::RouteExt;
use poem::listener::{Listener, TcpListener};
use poem::{Route, Server, get};

let route = Route::new().at("/health", get(health)).bails(app);
let acceptor = TcpListener::bind("127.0.0.1:3000").into_acceptor().await?;
Server::new_with_acceptor(bails_poem::watch(acceptor)).run(route).await
```

An application under a base path is mounted with `.bails_at_base_path(app)`. Poem does not cancel a request whose
connection dropped; `bails_poem::watch` makes it do so (#760).

### Rocket

`bails-rocket` (#682) mounts the application on routes that rank after Rocket's own, at its base path when it has one.
It is built on Rocket 0.6.0-rc.1 and needs Rust 1.95:

```rust
use bails_rocket::Watched;
use rocket::listener::DefaultListener;

let rocket = rocket::build().mount("/", rocket::routes![health]);
let rocket = bails_rocket::mount(rocket, app.clone());
rocket.launch_with::<Watched<DefaultListener>>().await?;
app.stop().await;
```

On a `Watched` listener a request stops with its connection, which Rocket alone does not do (#755).

### Salvo

`bails-salvo` (#681) makes the application a router, pushed after the application's own routes:

```rust
use salvo_core::prelude::*;

let routes = Router::new()
    .push(Router::with_path("health").get(health))
    .push(bails_salvo::router(app.clone()));
let acceptor = TcpListener::new("127.0.0.1:3000").bind().await;
Server::new(acceptor).serve(routes).await;
app.stop().await;
```

An application under a base path is mounted with `bails_salvo::at_base_path(app)`.

In the snippets of these three, `health` is a handler of the server's own. All three upgrade the pages' WebSockets;
each crate's documentation says where its server differs from Axum.

### Hyper, without an adapter

[`examples/plain-hyper`](examples/plain-hyper/) (#678) serves an application with `hyper` and `hyper-util` alone, over
HTTP/1.1 and HTTP/2, with its pages' WebSockets through `tokio-tungstenite`, and a graceful shutdown. Its `serve`
function is the code to copy:

```rust
let listener = TcpListener::bind("127.0.0.1:3000").await?;
plain_hyper::serve(listener, app, async {
    let _ = tokio::signal::ctrl_c().await;
})
.await;
```

`cargo run --example plain-hyper`, then open <http://127.0.0.1:3000/> in two tabs: a link in one pushes to both.

### AWS Lambda

[`examples/serverless-lambda`](examples/serverless-lambda/) (#683) serves an application through `lambda_http`,
behind API Gateway or a function URL. No process lives past its requests, so its `stateless` function keeps the page
states and the sessions in the browser, sealed and encrypted under keys drawn from one secret, and every instance of
the function given that secret reads what any other wrote. Each answer is sent whole; server-sent events and
WebSockets are refused with `501 Not Implemented`, so pages keep to their events and there is no server push. The
sessions are not swept, as nothing runs between requests.

```rust
let app = serverless_lambda::stateless(App::builder().mount::<CounterPage>("/"), secret).build();
serverless_lambda::serve(app).await
```

Build it with `cargo lambda build --release --example serverless-lambda`, and give the function a random
`BAILS_SECRET` of 64 hexadecimal digits.

### Cloudflare Workers

[`examples/serverless-workers`](examples/serverless-workers/) (#752) serves an application on
`wasm32-unknown-unknown`. As on Lambda, the page states and the sessions travel sealed with the browser, so any isolate
answers any event. Build it with `worker-build --release`, and give the worker a random `BAILS_SECRET` of 64
hexadecimal digits as a secret.

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) has the rules every change follows: a client in plain JavaScript, nothing ported
from Wicket and no "Wicket" in a name, Rust's naming without an `I` before a trait, how Wicket's interfaces and
classes become traits, structs and closures, and the checks before a pull request.

## Security

Report a security problem in private, not in an issue: [SECURITY.md](SECURITY.md) says how, and what happens then.

## License

Licensed under the [Apache License, Version 2.0](LICENSE).

The widgets' browser side (`crates/antilia-widgets/assets/` and `widgets/src/rendered/`) comes from
[Advanced Widgets](https://github.com/reiern70/advanced-widgets), under the Apache License, Version 2.0, and is
maintained in Bails.
