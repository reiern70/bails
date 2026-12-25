# Examples

Small applications that show Bails at work, and act as the acceptance test of each version: their tests run with the
rest of the workspace's.

- [`counter`](counter/): a number, a label that shows it and links that change it, as a panel the page shows twice:
  over plain `POST` and over Ajax. In English, Spanish, French and German.
- [`guestbook`](guestbook/): the messages visitors left, a page at a time, loaded for each request from a store the
  application does not own, signed with a form that checks what it is sent, added, removed and paged through by Ajax,
  in English, Spanish, French and German, the language chosen kept in the session, and the entries as JSON from a
  resource of their own.
- [`coupons`](coupons/): discount codes, each with a button that copies it, the first widget of Advanced Widgets
  (`antilia-widgets`): the buttons start when the page loads, a code added by Ajax comes with its button, one removed
  takes its button with it, and the page's look, light, dark or the browser's, is changed by Ajax. In English, Spanish,
  French and German, with the widgets' own texts, such as what screen readers hear once a code is copied.
- [`people`](people/): a thousand people in the data table of Advanced Widgets: the browser loads their rows as JSON
  a page at a time, its navigation turns the pages, its headers sort them by name or city, a form searches them, a
  row's button greets its person, the rows' check boxes select them, kept in the page's state, and the footer tells
  how many the search keeps. At `/table`, the same people rendered on the server by Bails' own data table: its
  navigator, its headers and its filter row update the table alone by Ajax, or post without the client. In English,
  Spanish, French and German, with the texts of the widgets and of Bails' table.
- [`contacts`](contacts/): an address book whose contacts are added in a dialog of Advanced Widgets, opened and closed
  by the server and kept open in the page's state: its form refuses what it must by Ajax, in the dialog, which stays
  open; a name the book has opens a second dialog over the first; Escape, the close buttons, «Cancel» and «Back»
  close them, and the server follows; and notifications say what was added, removed, or not. In English, Spanish,
  French and German: the page, the form's labels and messages, and what the handlers say.
- [`booking`](booking/): a booking form with the inputs of Advanced Widgets: the guest and the companions, chosen in
  auto-completes among those the server finds as the user types; the country, in a drop-down of choices in groups;
  the room, the extras, in a drop-down of several; the arrival and the airport pickup, in date pickers; and the wishes,
  chips typed in or suggested. Each converts and checks what it is sent and shows its error, and the form posts with
  or without the client. Its theme and its look, Antilia's, Bootstrap's or daisyUI's, are chosen in drop-downs and
  change the page by Ajax, or load it anew with the framework's style sheet when the choice needs another framework.
  In English, Spanish, French and German: the page, the fields' messages, the names of the choices, kept as words of
  their own, and the summary.
- [`account`](account/): an account's settings in the tabs of Advanced Widgets: its profile, its plan and its
  invoices, each panel rendered by Ajax when its tab is chosen, the tab kept in the page's state and in its URL, so a
  page loaded again or a bookmark opens at it, and each tab a link that works without JavaScript; the plan upgraded in
  its tab shows in the invoices' tab. The team's tab invites someone with the wizard of Advanced Widgets, step by
  step: Next checks the step shown, Previous keeps what was typed, a note's step shows when asked for, and Finish adds
  the invitee to the team. In English, Spanish, French and German.
- [`album`](album/): an album whose photos and notes the resumable uploader of Advanced Widgets sends in pieces over
  tus: each file shows its progress, pauses, resumes where the server says it got, and is refused, with the field's
  text, when it is too large, of a type the field does not take, told by its content, or one too many; the form saves
  the files finished, which the handler moves into the album, and sends them whole when the uploader does not start.
  The album's folder may have a limit of bytes, past which a file is not kept and the page says why; the examples'
  site gives each visitor a folder of its own (#200). In English, Spanish, French and German, the uploader's texts
  too.
- [`claims`](claims/): a repair claim with a photo and attachments in Bails' own file fields, without Advanced
  Widgets: each field's limits and kinds are checked as the bytes come, a file refused says why beside its field, the
  handler moves the files it takes into the claims' folder under names of its own, and while an Ajax submit sends
  them, a bar shows how much went. It posts with or without the client. The folder may have a limit of bytes, and the
  examples' site gives each visitor a folder of its own (#200). In English, Spanish, French and German, with the file
  fields' messages of Bails.
- [`tasks`](tasks/): a list of tasks shared by everyone who opens it: what one visitor adds, finishes or removes, the
  server pushes to every other page open on it, over server-sent events, and each renders its list again, by Ajax, in
  its own session, and says who did what with a notification of Advanced Widgets; or, with `BAILS_WEBSOCKETS=1`, over
  one WebSocket each, which brings the pushes and takes the page's events. In English, Spanish, French and German,
  each page in its own visitor's language: a push carries what happened, and each page says it in its own. A board
  apart pushes to a topic of its own, so the examples' site gives each visitor a list of its own, shared by that
  visitor's tabs alone (#200).
- [`notes`](notes/): a notebook with the menu of Advanced Widgets: a bar along the top whose drop-downs and submenus
  hold the note's commands, each with its icon, and a menu down the side whose notebooks open in place. The items are
  links to pages or events whose handlers update the page by Ajax, the menu too when its items change: «Save» is
  enabled while the note has changes, the look chosen in «View» is the current one, and the administration's
  drop-down shows once the user signed in as an administrator. Without JavaScript the bar's links and events work as
  links. In English, Spanish, French and German: the menus' items and what each command says it did.
- [`themes`](themes/): the theme editor of `antilia-widgets` (#231): a theme made from a built-in one, light or dark,
  by changing its colors, each with a color picker and its value as text, which the server reads through a strict
  grammar of colors and refuses with a message when it reads none. The widgets of a preview, its tabs, a drop-down,
  buttons, a table and notices, show the theme as it is edited, from a style sheet the editor serves with the page's
  nonce, and «Use it on the whole page» puts the page under it too; text whose contrast is too low is warned of; and
  the theme's style sheet and the Rust of its `Theme::custom` are there to read and to download. The theme stays in
  the page's state, never in a cookie. Without JavaScript, «Apply» posts the colors. In English, Spanish, French and
  German.
- [`workshop`](workshop/): a workshop's two sessions, each with its seats and a link that reserves one by Ajax, with
  the attributes of its calls (#186): while a reservation waits or is on its way, the link's own indicator shows in
  place of the veil over the page, and the call sends the visitor's time zone, which a function of the page's script
  gives and the handler reads typed, refusing one that is none. Its clock renders itself again every second, by a
  timer, and under it the page says what the visitor's browser told of itself as the page loaded, which the session
  keeps. Its sign-up form checks its input as the visitor types, once they stopped, without taking it, with a group
  of radio buttons and one of check boxes, and counts down what the note has left. The application gives every page
  its description and theme color, and its decorator moves the page's script to the end of the `<body>` (#182); in
  production (`BAILS_MODE=production`) its two style sheets come as one bundle. Without JavaScript the links reserve as
  links, and the form checks its input when it is sent. In English, Spanish, French and German, with the plurals each
  asks for, and the page's description in the request's language.
- [`lifecycle`](lifecycle/): the application's listeners (#181), one journal that is its request, page, component,
  session and application listener at once. The page shows what they heard of the request that rendered it, in order,
  from its start to its render; a click is answered by Ajax with what was heard of it, and without JavaScript the
  page's next version shows what was heard of the redirect to it. The journal's page listener refuses a link's events
  before their handler, as an application's rule for every page would, in one place. The page shows the sessions kept
  now, which a language chosen in the bar, a sign-in and a sign-out change, what the pages counted, and the last
  requests, with their status, their outcome, the time they took and the components they rendered; in development the
  journal gives every component's element a `data-testid`. The server's log prints a line for each request, and the
  application stops on Ctrl-C, which the journal hears. Its `builder` takes the journal too. It is not on the
  examples' site, which logs no request. In English, Spanish, French and German.

Each is a crate of the workspace, in a folder of its own: the application in `src/lib.rs`, its templates next to it,
`src/main.rs` serving it on Axum, and its tests, which drive it with the tester (`bails-test`), in `tests/`. Their pages
extend one layout, [`layout.html`](layout.html), which writes the `<html>` and the `<head>` with the favicon's links
(`<bails:extend layout="../../layout.html">`, see [Layouts](../docs/layouts.md)); each page's `<bails:head>` gives its
title. The layout's `<html>` has no `lang`, nor does the guestbook's own: Bails writes the `lang` of
the language each request is answered in (#252), in an application with texts. Each example's texts are in its
`texts/` folder, the same files and keys for each language, which the site's tests check, with the `lang` of each
example's page in each language. Run one from the workspace's root:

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

Then open <http://127.0.0.1:3000/>. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`. Their tests:

```sh
cargo test -p counter -p guestbook -p coupons -p people -p contacts -p booking -p account \
  -p album -p claims -p tasks -p notes -p showcase -p themes -p workshop -p lifecycle
```

The JavaScript client's tests in a browser (`crates/bails-browser-tests`) click through them too, in a real Chrome or
Chromium.

Each example's `app` is built from its `builder`, which [`deploy/site`](../deploy/site/) takes to serve the examples
in one process, each at a host of its own (`people.localhost:3000`), with its own stores and limits, each visitor with a
copy of its own of the guestbook and of the showcase's products (#175):

```sh
cargo run -p bails-site
```

Then open <http://localhost:3000/>, the showcase, whose home links each example.

[`favicon`](favicon/) is not an example: it serves Bails' favicon, from [`docs/logo/`](../docs/logo/), which every
example's router starts from and the examples' layout links.

[`frameworks`](frameworks/) is not an example either: it serves the style sheets of Bootstrap 5.3.9 and daisyUI 5.7.50,
which the looks and themes of the widgets made of them need (#223), as the booking example loads them. They are
Bootstrap's and daisyUI's own files, each under its MIT license, which sits next to it in
[`frameworks/vendor/`](frameworks/vendor/): [`LICENSE-bootstrap`](frameworks/vendor/LICENSE-bootstrap) and
[`LICENSE-daisyui`](frameworks/vendor/LICENSE-daisyui). `node examples/frameworks/scripts/fetch.mjs` takes them out of
their npm tarballs, whose integrity it pins, and `--check`, which CI runs, fails unless the committed files are those.

[`guide`](guide/) is not an example either: it compiles and runs the code of the
[tutorial](../docs/tutorial.md), of [Reusing components](../docs/reusing-components.md), of
[Converting a Wicket application](../docs/converting-an-application.md) and of
[Moving a Wicket application to Bails](../docs/migrating-from-wicket.md) as doc tests, and holds their templates.

[`moved`](moved/) is an application moved from Wicket (#35): a small library with its books in a table, a guestbook, a
form with every kind of field and a page for the librarian alone. Its folder has the Wicket application too, and what
`cargo bails-convert` wrote of it, so a diff shows the work done by hand. Its tests say the same as the Wicket ones. It has
its own layout, no bar, and the two languages it had, and it is not on the examples' site. Run it with `cargo run
--example moved`; its [README](moved/README.md) says how to run the other.

[`site-bar`](site-bar/) is not an example either: it is the bar on top of every example (#222), `SiteBar`, one
`<div bails:id="site_bar">` in a template and one field in `build()`, with `.site_bar()` on the builder. It chooses the
theme and the look of the whole page, which it writes on `<html>` and keeps in the cookie `bails-look`, and asks for
the framework's style sheet they need. An example that chooses its own, as booking does, keeps them in its state with
`.keeps(theme, look)`, and the bar shows and changes those. On the examples' site it also leads back to the showcase. Its
last choice is the language, `LanguageChoice` (#224), one of English, Spanish, French and German, which the
application keeps with `set_language`, and the site in the cookie `bails-lang`; it shows in an application that adds
the bar's texts to its own with `site_bar_texts`, as every example does, and `.language(component)` puts another
component in its place.
