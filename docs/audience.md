# Who Bails is for

Who Bails is for, what sets it apart, what works against it, and what would decide whether people take it up (#34).
The README's first paragraph says the same in a few lines, and the guide and the announcement (#33) will too. The
answer to "would people be interested?" is yes, a niche, not a mass audience.

This page is kept up to date as the framework grows: each point says what works today and what is still coming, with
its issue. Bails is not released yet; the first version is being built in the milestone
[0.1 Minimal framework](https://github.com/reiern70/bails/milestone/1).

## Who

- Developers who know Wicket, JSF or Phoenix LiveView and move to Rust.
- Teams building back offices and internal tools in Rust who do not want a JavaScript front end.
- htmx users who want components, form validation and tests on top of their server-rendered pages.

## What sets it apart

- **Templates checked at compile time.** A template is plain HTML with `bails:id` attributes, read when the crate
  builds (`#[template]`). A missing component, a component for an id the template lacks, or a component that cannot
  hold the ids nested in its element does not compile (#2, #3). Lenses into the page state are checked as well: a
  field that does not exist does not compile (#4). Works today.
- **Pages that keep their state without holding a socket open.** A page's state is a plain `serde` struct, not a
  component tree. It is kept on the server (`MemoryStore`), or signed, and optionally encrypted, into the page itself
  (`SealedStore`), which needs no storage on the server (#5). What a page shows of a database is loaded for each
  request and never stored (`DataPage`, #29), so the state stays small. Events and Ajax go over plain HTTP, and no
  connection stays open between requests (#6, #10). Works today. Stores in a SQL database or Redis, shared by several
  servers, come in #15.
- **A headless tester**, in the spirit of `WicketTester`. `bails-test` drives the application in memory as a browser
  does, through the same `tower` service a server mounts, and asserts what a page shows by component path and what an
  Ajax answer updated (#8). Works today. Tests of the JavaScript client in a real browser come in #16.
- **Forms with conversion, validation and feedback** (#9): convert, validate, then update the model, with the errors
  kept per field. Being built for 0.1, not merged yet.
- **No inline JavaScript.** The application serves the JavaScript client as a file of its own, and the server never
  sends code to run: only HTML, and the names of functions the application's own scripts registered with the client. The
  scripts and style sheets components need are files too, named by their URLs (#60). So pages work under a strict
  Content Security Policy (#18, #10). Works today; the application sets the policy's header itself.
- **The look of Advanced Widgets** (#23): its data table, dialogs and notifications, reusing their browser side. Not
  started. What it needs from the core is there: the client leaves alone an element that a widget draws itself
  (`data-bails-widget`), a component answers at URLs of its own, such as a table's rows as JSON (#27), and it brings the
  scripts and style sheets it needs into the page's head, by Ajax too (#60).

## What works against it

- Leptos and Dioxus already take most of the attention for web UIs in Rust.
- htmx with a template engine is good enough for many.
- Wicket itself is a niche in Java.
- It is a one-person project, so trust depends on documentation, examples and steady releases. Today there are the
  README, the API documentation, [the Ajax protocol](ajax-protocol.md) and two examples, a counter and a guestbook
  (#12); no release yet.

Each point gets its answer in #33: [Bails compared](comparison.md), with Leptos, Dioxus, htmx, LiveView and Wicket;
the release notes, the CHANGELOG and a release rhythm for trust.

## What would decide it

- A convincing demo: a full CRUD back office in very little code, with a polished look. It is the showcase of #33,
  after 0.1, and needs forms (#9), the data table (#32) and Advanced Widgets (#23). Its size in lines of code will be
  measured.
- Then the guide, [Bails for Wicket developers](for-wicket-developers.md), and a post on r/rust.
- For Wicket developers, the strongest reason to try Bails: moving a Wicket application to Bails page by page, with
  both running side by side, instead of a rewrite from zero (#35).

#33 prepares the demo, the guide and the post.
