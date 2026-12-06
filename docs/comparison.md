# Bails compared

How Bails stands next to the other ways of writing a web interface in Rust, and next to
[Apache Wicket](https://wicket.apache.org), whose ideas it is built on: what each does well, what Bails does that
they do not, and where Bails is worse. It is written by the people who write Bails, so it is partial by nature;
corrections, by issue or pull request, are welcome. What it says of the other projects is how they work as of
December 2026, in broad lines; their own documentation has the details.

The audience Bails is for, and what would decide whether they take it up, is in [Who Bails is for](audience.md).

## In one paragraph

Bails renders HTML on the server from plain templates, read and checked against the code when the crate compiles.
A page keeps a small `serde` state between requests, not a component tree and not a socket; its components are
built from that state for each request. Events go to the server over plain HTTP, and the answer re-renders the
components the handler names, which a small client (33 KB, 10 KB gzipped) puts in place. Forms convert and validate
as Wicket's do, a headless tester drives pages in memory, the server never sends code, and pages work without
JavaScript. The price: every interaction is a round trip to the server, and Bails is young, small and the work of
one person.

## Leptos and Dioxus

[Leptos](https://leptos.dev) and [Dioxus](https://dioxuslabs.com) are where most of the attention for Rust web UIs
goes, and they are much further along than Bails: releases, books, many contributors, many users.

- **How they work.** Components are Rust functions that write their markup in a macro (`view!`, `rsx!`). Leptos
  updates the page with fine-grained reactive signals; Dioxus is closer to React, with hooks and a virtual DOM. The
  code runs in the browser, compiled to WebAssembly, and on the server, which renders the first HTML and hydrates it;
  server functions call back to the server. Dioxus also renders to desktop and mobile, and has a LiveView renderer.
- **What they do that Bails does not.** Interaction without a round trip: a signal changes, the page changes, no
  request. Offline and highly interactive screens (drag and drop, canvas, editors) fit them; Bails would need a
  widget's own JavaScript for those. One language for the client and the server. Desktop and mobile with Dioxus.
- **What Bails does that they do not.** No WebAssembly and no build step for the browser: the page is HTML and one
  small script, so the first page is light and works without JavaScript. Templates are plain HTML files a designer
  can open in a browser. The state of a page lives on the server, between requests, and a test drives pages in
  memory without a browser (`bails-test`). The page needs nothing inline, so it runs under a strict Content Security
  Policy without nonces; WebAssembly needs `'wasm-unsafe-eval'` in the policy, and hydration usually writes inline
  scripts that need a nonce or a hash.
- **Which one.** An application whose screens are mostly forms, tables and dialogs over a database, a back office or
  an internal tool, fits Bails' model. An application whose screens are themselves programs fits Leptos or Dioxus.

## htmx with Askama or Maud

[htmx](https://htmx.org) with a template engine, [Askama](https://github.com/askama-rs/askama) or
[Maud](https://maud.lambda.xyz), on Axum, is the other server-side way, and for many applications it is enough.

- **How it works.** Attributes on the HTML (`hx-get`, `hx-post`, `hx-target`, `hx-swap`) make the browser request a
  fragment and swap it in. The server is any web framework: each fragment is a route the application writes, and
  renders with its templates. Askama checks a template against its struct when the crate compiles; Maud's `html!`
  is Rust code. State lives where the application puts it: the database, the URL, the session.
- **What it does that Bails does not.** It is small, simple and widely known, and any server in any language can use
  it. Nothing sits between a route and its HTML. There is a large community, and many examples.
- **What Bails does that it does not.** Components with their own state, events and Ajax updates, without a route
  for each fragment: a link's handler changes the state and names the components to re-render, and Bails finds them,
  renders them and writes the URLs. Forms that convert, validate and show their errors per field, and keep what was
  typed. Versions of a page in its URL, so the back button and a reload show what the user saw. A tester that drives
  the page by component path. Templates are compile-time in both; Bails also checks that every id in the template has
  its component and every component its id.
- **Content Security Policy.** htmx can run under a strict policy with some of its features turned off (the
  attributes that evaluate code, its inline indicator styles); Bails' client needs no such care.
- **Which one.** For a few interactive pieces on mostly static pages, htmx is lighter. For many screens of forms and
  tables with state, Bails writes less glue.

## LiveView-style libraries

[Phoenix LiveView](https://hexdocs.pm/phoenix_live_view) (Elixir) holds each page's state in a process on the
server, over a WebSocket, and sends the browser diffs of the HTML when it changes. Rust has renderers in that style
too, such as the LiveView renderer Dioxus has had.

- **What they do that Bails does not.** The state is in memory, next to the socket, so an event costs no load and
  save of the state, and the server pushes changes at any time. Phoenix LiveView is mature and has a large community.
- **What Bails does that they do not.** No socket is held while the user reads: the state is stored between
  requests, in memory, sealed into the page itself, in a SQL database or in Redis, so a lost connection, a server
  restart or a deployment loses nothing, and a page open for hours costs its stored state, a few bytes on the
  benchmarks' page, rather than a process.
  Pages work without JavaScript. Push is there when wanted, over server-sent events or a WebSocket
  ([#13](https://github.com/reiern70/bails/issues/13), [#14](https://github.com/reiern70/bails/issues/14)), but the
  socket carries messages only, never the state.
- **The cost.** Each event loads and saves the page's state: 4 to 22 µs with the memory and the sealed stores on the
  page of the benchmarks, more with a database. An answer carries the re-rendered components' HTML, not a diff of
  it.

## Apache Wicket

Bails takes Wicket's ideas: plain HTML templates with ids, typed components, models, Wicket's form processing, Ajax
that re-renders components, markup inheritance, texts by component path, a headless tester. [Bails for Wicket
developers](for-wicket-developers.md) maps them one by one. What it drops is the serialized component tree: a page
keeps a `serde` state, and the tree is built from it for each request.

[Benchmarks](benchmarks.md) measures one page written in both: 2,000 rows of 10,000 components, on one machine. With
one user, the server's time at the median, Bails' times taken after
[#141](https://github.com/reiern70/bails/issues/141) and [#168](https://github.com/reiern70/bails/issues/168) on the
same machine ([The links' keys](benchmarks.md#the-links-keys-168)), its page's HTML after
[#140](https://github.com/reiern70/bails/issues/140) ([Ids only where needed](benchmarks.md#ids-only-where-needed-140)):

| | Bails | Wicket |
|---|---:|---:|
| First GET | 2.92 ms | 28.11 ms |
| Ajax click on one row | 0.19 ms | 9.07 ms |
| Ajax update of all 2,000 rows | 3.20 ms | 34.77 ms |
| State kept per page | 9 B to 5.9 KB | 621 to 680 KB |
| Resident memory with 1,000 sessions holding the page | 14 MB | 3,851 MB (1,066 MB of heap in use) |
| Startup to the first answer | 16 ms | 1,501 ms |
| The page's HTML, gzipped | 58.2 KB | 31.0 KB |

Wicket 11 ran on Jetty in deployment mode, with its default page manager: the page kept in the session, serialized
with `JavaSerializer` and written to disk by `DiskPageStore`, the customers behind a `LoadableDetachableModel`. Its
heap was fixed at 4 GB, so its resident memory follows the collector more than its need; after a full collection
the heap held about 1 MB per session ([Memory](benchmarks.md#memory), [Fairness](benchmarks.md#fairness)).

The last line is against Bails: its page is larger, as each of its links carries the page's state and a random key, so
it works without the client, where Wicket writes a script per Ajax link. Both write ids only where they are needed,
Bails since [#140](https://github.com/reiern70/bails/issues/140). Escaping HTML and growing the output buffer, a third
of Bails' render time, became cheap in #141, and the keys of the links that work without the client in #168. The data is
in memory on both sides; with a database query in each request, the difference a user notices shrinks by the query's
time. The benchmarks say [what they do not cover yet](benchmarks.md#what-this-part-does-not-cover-yet).

Wicket has what Bails does not: twenty years of use, a large set of components (and Wicketstuff's), books, a
community, and the Java ecosystem around it. It reloads templates in development without a rebuild. Some of its
features are still missing in Bails: automatic links, an authorization strategy, an outer form's submit that
processes the forms inside it ([the list](for-wicket-developers.md#what-is-still-missing)).

## Where Bails is worse

Across all of the above:

- **It is young and small.** No release yet: 0.1 is not on crates.io, and the interfaces still change. One person
  writes it. Trust rests on its documentation, its tests and its examples.
- **Every interaction is a round trip.** What a client-side framework does at once, Bails does after a request to the
  server. Rich controls come from the widgets' own scripts ([Advanced
  Widgets](https://github.com/reiern70/advanced-widgets), by the same author), not from Bails.
- **Larger pages.** Its links carry the page's state and a key, so they work without the client: the benchmarks' big
  page is 58 KB gzipped, against Wicket's 31 KB. And more allocations per render than needed
  ([#141](https://github.com/reiern70/bails/issues/141)).
- **Templates are compiled.** A change to a template is a rebuild, with Rust's compile times.
- **Few components.** Labels, links, lists, panels, forms and their fields, a data table, and the widgets of Advanced
  Widgets in `antilia-widgets`; no large library yet.
- **The web only.** No desktop or mobile renderer, no offline mode.

---

Apache Wicket and Wicket are trademarks of the [Apache Software Foundation](https://www.apache.org). Bails is built on
the ideas of Apache Wicket; it is not a project of the Apache Software Foundation, nor endorsed by it.
