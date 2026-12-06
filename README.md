# Screenshots

Screenshots of the Advanced Widgets in Bails (#23), taken in Chromium from the examples. This branch only holds pictures; it is never merged.

- `61-clipboard/`: the coupons example, the copy-to-clipboard button (#61), light and dark.
- `62-table/`: the people example, the data table with rows as JSON (#62): paging, sorting, search, selection, a row action, dark.
- `63-dialog/`: the contacts example, the dialog and the notifications (#63): a dialog open, a form error inside it, two stacked dialogs, a notification after saving, dark.
- `64-inputs/`: the booking example, the inputs as form fields (#64): drop-down, multiple drop-down, date picker, chips, auto-complete, a refused value, dark.
- `101-logo/`: the proposals for the Bails icon and logo (#101): an overview of all eight, and a sheet per proposal with the icon at 256, 64, 32 and 16 px, as a favicon, with the word beside and below it, light, dark and in one colour; and the chosen one, the shield, at every size it is used at.
- `65-tabs/`: the account example, the tabs and the wizard (#65): tabs with the chosen one in the URL, the overflow menu, a wizard step with an error, the last step, finished, dark.
- `66-uploads/`: the album example, resumable uploads (#66): empty, uploading with progress, paused, resumed and finished, a refused file, the form saved with its uploads, dark.
- `99-dark-tables/`: the people, contacts and account examples in the dark look, before and after the fix of the table's dark colours (#99).
- `100-copy-label/`: the copy button's check mark in place of its label after copying (#100), light and dark, and the button after the mark goes.
- `104-look-ajax/`: the booking example's scroll bars follow a look changed by Ajax (#104): light, dark by Ajax, dark with the country drop-down open.
- `aw198-chips/`: Advanced Widgets' chips in the dark theme (AW #198), before and after, in Wicket, React and Svelte, with the Antilia, Bootstrap and daisyUI looks, light and dark.
- `32-server-table/`: the server-rendered data table (#32) on the people example's /table page: first page, third page, sorted by name, filtered with a row's link clicked, no records; light and dark.
- `13-push/`: server push (#13), the tasks example: a shared to-do list in two browsers, a change in one shown in the other by a push.
- `14-websocket/`: the tasks example over WebSockets (#14): pushes and events over the socket, the login's cookies set through the sealed handoff, and the fallback when the socket is refused.
- `113-menu/`: the menu bar of Advanced Widgets on Bails (#113), light and dark: the File menu with its Export submenu open, the admin entries shown once signed in, and the View menu marking the current look.
- `155-crud/`: the reusable CRUD panel (#155) in examples/crud, light and dark: the list, search and sort, a new product, an edit refused by validation, saved, the delete question, in Spanish, and without JavaScript (the server-rendered table and its edit dialog).
- `185-announce/`: events between components (#185) in examples/crud, light and dark: the line above the table that hears the CRUD panel's `crud::Changed` announcements, before any change and after an add, a save and a delete, without knowing the panel.
- `175-hosting/`: the examples as hosted at bails.<domain> (#175), light and dark: the index page linking each example at its own host, and the CRUD example as served behind Caddy on the stand-in.
- `186-ajax/`: Ajax attributes (#186), the workshop example, light and dark: a link's own busy indicator while its call is on its way, without the page's veil, and the seat reserved.
  Timers: the workshop clock, a self-updating component, and the same clock a few ticks later.
  Validating: the workshop sign-up form checked as the user types, its radio and check-box groups, and the messages each field gets before any submit.
  Client info: the workshop showing what the browser told the server, its time zone, languages, screen and window, colour scheme, reduced motion and touch.
- `158-enclosures/`: enclosures (#158), the contacts example, light and dark: no contact chosen, a contact's email shown with its caption in an enclosure after «Show», and the enclosure gone again after «Hide», each by an Ajax update of the email alone.
- `223-themes/`: the widgets' themes (#223), the booking example in eight of Advanced Widgets' twelve themes (default, blue, green, navy, magenta, rose, grey, dark) with the extras drop-down open, side by side and one by one; and the booking page's ThemeChoice, its list open and the magenta and dark themes chosen through it.
- `182-head/`: head items for every page (#182), the workshop example, light and dark: the application's own style sheet and script, added to every page by `AppBuilder::head` and loaded under the page's nonce.
- `224-i18n/`: the examples in English, Spanish, French and German (#224), light theme: the counter after two Ajax clicks, and the contacts' dialog refusing an empty name and an address that is not one, each page with its `<html lang>` (#252). Batch 2: the workshop after a reservation and a form sent without a name, and the booking sent with nothing chosen, its messages on the inputs. Batch 3: the tasks, Ana's page after Bea, in English, added a task; the album and the claims, sent without a photo. The site: the index and the counter with its bar, each in the browser's language, its language chosen in the top bar.
- `223-looks/`: the widgets' looks (#223), the booking example in Antilia's, Bootstrap's and daisyUI's looks, each in the default and the dark theme, and Bootstrap's dark with the country drop-down open; Bootstrap's and daisyUI's own sheets are loaded only in their looks.
- `222-site-look/`: the examples' site after Advanced Widgets' own (#222): the index in the default, dark and browser's dark themes, its preview of an example while pointed at, and on a phone; the bar on top of the examples, crud in the default theme and in Bootstrap's dark, booking in daisyUI's rose, whose own choices the bar shows, the notebook on a phone, and the counter after magenta was chosen in the bar.
- `181-lifecycle/`: the lifecycle example (#181), in UTC and en-US: a fresh visit with what the listeners heard of it, in order; an Ajax click and a click the page listener refuses (403 among the last requests); Spanish chosen in the bar and signed in (a session created and given a new id); signed out; without JavaScript, what was heard of the redirect after a click; and dark.
