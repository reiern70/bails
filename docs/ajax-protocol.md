# The Ajax protocol, version 1

How the JavaScript client (#18) and the server (#10) talk: the markup the server writes, the requests the client
sends, and the answers it applies; and the client itself, where the application serves it and what it offers the
page's own scripts. Server-sent events (#13) and WebSockets (#14) will carry the same answers. The names are constants
in `bails::ajax`, and the answer is `bails::ajax::AjaxResponse`.

## Markup

- An element that sends an event has one attribute per event, `data-bails-on-<event>="<url>"`:
  `data-bails-on-click`, `data-bails-on-change`, `data-bails-on-submit`. The URL is the server's business; the client
  only posts to it.
- The client listens on the document, so the page needs no inline JavaScript and works under a strict Content Security
  Policy. It listens for `click`, `dblclick`, `change`, `input`, `submit`, `keydown`, `keyup`, `focusin` and
  `focusout`. For an event it takes the closest element, from the event's target up, with that event's attribute. It
  prevents the browser's default action for `click` on links and buttons and for `submit` on forms.
- An event the browser does not have, such as a data table's row action (#62), is fired by a script with
  `Bails.fire(element, event, fields)` (see [The client](#the-client)): its name is any of ASCII letters, digits and
  `-`, and the element, or the closest one around it, has its attribute, `data-bails-on-action`.
- The page's `<head>` holds `<meta name="bails-state" content="<state token>">`, the token of the page's state, and
  `<meta name="bails-token" content="<request token>">`, the session's token against cross-site requests. The client's
  `<script>` follows them (see [The client](#the-client)).
- A page that has calls to make once it has loaded, those an event kept for the next page the browser shows (#63), holds
  them after the tokens as JSON, `<meta name="bails-calls" content="[{&quot;name&quot;: ...}]">`, the same
  `{ "name", "args" }` objects as an answer's `calls`: data, not code. A page without such calls has no such element.
- After the client come the scripts and style sheets the page's components asked for (#60), each once, in the order
  first asked: `<link rel="stylesheet" href="<url>" data-bails-head="<url>">` and
  `<script type="module" src="<url>" data-bails-head="<url>"></script>`. `data-bails-head` holds the item's key, its
  URL, so the client knows what the page has. They are URLs, never inline code. Modules are deferred, so they run once
  the page is read, and find the client.
- A component that Ajax can update has `id="<markup id>"`: its path with the prefix `bails-`, as in `bails-form:name`.
  A hidden component that Ajax may show later renders a placeholder element with the same id.
- An element whose content a component draws itself in the browser, such as a data table's rows or a drop-down's list
  (#23), has `data-bails-widget="<version>"`. An update leaves such an element alone, its attributes and its content,
  while the version stays the same, and replaces it whole when the version changes or the attribute goes: it is never
  morphed. The server changes the version when what it wrote of the element changes, such as the widget's options.

## Request

- `POST` to the URL of the attribute, with the header `Bails-Ajax: 1`.
- The body is `application/x-www-form-urlencoded` and always holds `bails-state` and `bails-token`, with the
  client's current values. Besides:
  - `submit`: the form's fields, as the browser would send them, and the name and value of the button that submitted
    it. A file input that holds no file sends nothing.
  - a `submit` whose form holds a file (#66) goes as `multipart/form-data` instead: `bails-state` and `bails-token`
    first, then the form's fields in the order of the form, each file a part with its file name and type, then the
    button. The server reads the body as it comes, checks the request token before a file's first byte goes anywhere,
    and gives each file to the application's `FileParts`, whose text is the field's input in place of the file; a file
    it refuses is the field's error. Its fields together are within the application's body limit, its files within its
    file limit (`413` past either), and a file before the request token is refused (`403`).
  - `change` and `input` on a form control with a `name`: that control's name and value.
  - an event a script fires with `Bails.fire`: the fields it gives, in their order.
  - other events: nothing more.
- One request at a time per page; the others wait in a queue, in order. Each goes once the answer to the one before
  it has been applied, with the state token of that answer. The fields are read when the event happens, the tokens when
  the request goes.
- When the last request that waits is an `input` or `change` of an element, a newer one of the same element and event
  takes its place, so typing sends the last value only. A form's `submit` is dropped while another of the same form waits or is on its way: the guard
  against double submits.

## Answer

`200` with `Content-Type: application/json`, an object with these keys; all but `v` may be missing:

- `v` (number): the protocol version, `1`. A client that does not know the version reloads the page.
- `redirect` (string): go to this URL, and apply nothing else.
- `reload` (boolean): when `true`, reload the page and apply nothing else; the answer when the page's state has
  expired.
- `state` (string): the page's new state token, for the `bails-state` meta element and the next request.
- `url` (string): the page's new URL, which replaces the current entry of the history (`history.replaceState`), so
  reloading and bookmarks show this version: the page's URL with the version's token in `s`. When the page gives the
  parameters of its state's URL (`Page::params`, #65), such as the tab chosen, it is the URL of those parameters, so
  the address bar follows what the page shows; else the one the page was opened with.
- `head` (array of `{ "kind": "script" | "style", "url" }`): the scripts (ES modules) and style sheets of the components
  the answer updates (#60), each URL once, in the order first asked; the server sends them whether or not the page has
  them. The client adds to the page's `<head>` those that no element's `data-bails-head` names, as the page writes
  them, and waits until each has loaded, or failed to, before it goes on. It skips an item of a kind it does not know.
- `updates` (array of `{ "id", "html" }`): in order, the element with markup id `id` becomes `html`, its new outer
  HTML with the same id. The client morphs the element into it, keeping the focus, the caret and typed input where the
  element stays. An id that is not in the page is skipped. Elements are matched by their `id`, and otherwise by their
  place and tag; the `data-bails-widget` elements as the markup says.
- `focus` (string): the markup id of the element to focus once the updates are applied.
- `calls` (array of `{ "name", "args" }`): once the updates are applied, in order, call the functions the application
  registered with the client under these names, with these arguments (`args` may be missing: no arguments). The server
  never sends JavaScript to run, which a strict Content Security Policy would block.

The client applies them in this order: `redirect` or `reload`; then `state` and `url`; then `head`, waiting for its
items to load; then `updates`, `focus` and `calls`, so the components find their scripts and style sheets.

The server (#10) answers an event whose handler adds components, moves the focus, calls a function, or is an Ajax
behavior (`ComponentExt::on`) with `state`, `url` and those `updates`, the `head` items of the components they render,
`focus` and `calls`: the rest of the page stays as it is.

A handler may also ask for a call that follows the browser to the next page it shows (#63,
`EventContext::call_on_next_page`), such as a notification of what it did. An answer that keeps the page makes it with
the others, in the order they were asked for. An answer that sends the browser to a page, `redirect` or a `303`
without the client, leaves it in the session, and the page the browser loads next holds it in its
`<meta name="bails-calls">`. The page makes it once: loaded again, it holds no such calls. An answer that keeps the
page also makes, first, the calls the session kept for the next page. A component the handler hid is updated to its placeholder. An
event whose handler asks for none of that, or adds the page itself, is answered with `redirect` to the page's new
version, which the browser loads whole, as it does without JavaScript; so is one whose handler sends the browser to
another page, and one whose handler logged the user in or out, which gives the session a new id and the page new tokens,
or changed the language (#28). A state that is gone is answered with `reload`.

Any other status, or no answer at all, is an error: the client leaves the page as it is, drops the requests that wait,
takes the veil away and shows a message.

## The client

The application serves the client itself, at `/_bails/client-<hash>.js` (`bails::ajax::client_url()`), where `<hash>`
comes from the file's content, with `Cache-Control: public, max-age=31536000, immutable`. The paths under `/_bails/`
are Bails' own: no page is mounted there. The crates built on Bails serve their scripts and style sheets there too, in
the same way (`bails::asset::Asset`, #61). The client's `<script>` comes right after the meta elements, at the end of
the page's `<head>`. It is not deferred, so the scripts after it, deferred or not, find the client.

While a request waits or is on its way, `<html>` has the class `bails-busy`. When it takes longer than a moment
(`veilDelay`), the client puts the veil over the page: an element of class `bails-veil` that takes the clicks. On an
error it sends the event `bails:error` to the document, with `{ status }` as its `detail` (`0` for no answer); unless a
listener cancels it, the client shows its message (`errorText`) in an element of class `bails-error` with
`role="alert"`, which a click takes away.

Once the page has loaded (`DOMContentLoaded`), after its deferred scripts and modules, which register their functions,
the client makes the calls of the page's `<meta name="bails-calls">`, in order, as an answer's (#63).

The page's own scripts reach the client as `window.Bails`:

- `Bails.fire(element, event, fields)`: sends `event` as the elements send theirs, through the same queue: to the URL
  of the attribute `data-bails-on-<event>` of `element` or of the closest element around it that has one, with
  `fields` after the tokens. `fields` is an object whose values are text, numbers or booleans, or lists of them sent
  under the same name; `null` and `undefined` send nothing, and `bails-state` and `bails-token` are the client's own.
  It returns whether the event is sent: not when no element has the attribute, as when the component is disabled, or
  when the page is going away. A widget sends its events so (#23), as a data table its row actions (#62).
- `Bails.register(name, fn)`: the function an answer's `calls`, or the page's, name `name`; it gets the call's `args`.
- `Bails.onNodeAdded(listener)`: `listener(element)` is called once an update has put `element` into the page: the
  element added, not each of its descendants. It returns a function that stops listening.
- `Bails.onNodeRemoving(listener)`: `listener(element)` is called before an update takes `element` out of the page,
  likewise.
- `Bails.onMessage(listener)`: `listener(message)` gets the messages the server pushes, once server-sent events (#13)
  or WebSockets (#14) carry them.
- `Bails.configure(options)`: `veilDelay`, the milliseconds before the veil shows (300); `timeout`, the milliseconds
  after which a request with no answer is an error (60 000); `errorText`, the message of an error.

`onNodeAdded`, `onNodeRemoving` and `onMessage` are what the `Host` of Advanced Widgets' `@antilia/core` needs (#23), so
its components start and stop with their elements.

## Component resources

A component answers for itself at URLs of its own (#27), such as a data table's rows as JSON or an export: the page
writes them, the client or the page's own scripts fetch them. They are not events: the answer is the resource itself,
not an Ajax answer, and the page in the browser stays as it is.

- The URL is the page's, with the state token in `s` and the resource in `r`:
  `/orders?s=<state token>&r=<path>.<name>`, where `<path>` is the component's path, as in `list:3:rows`, and `<name>`
  the resource's. The page writes it with the token of the version it renders; an Ajax answer that updates the
  component writes the new version's.
- `GET` (and `HEAD`) reads the version the token names, with its data loaded again for a `DataPage`. What the
  component changes in the state is dropped. The answer is what the component returns: any content type, a download,
  `304` to a conditional `GET`.
- `POST` may change the state, as an upload does. It must come from the page's own site (`Origin`, or `Sec-Fetch-Site`)
  and bring the request token, in the header `Bails-Token` or in the field `bails-token` of a form's body; a form's
  `bails-state` field, when there is one, names the version instead of `s`. The state as the component leaves it is
  saved as the page's next version, and the answer brings its token in the header `Bails-State`. The script that sent
  the request puts it in the `bails-state` meta element, where the client reads the token of each event it sends, so the
  next event reads that version.
- The request must bring the session the page belongs to. Without one the answer is `403`, and no session is begun;
  the state of another session is not found (`410` with the in-memory store). A hidden or disabled component, or one
  inside a hidden or disabled one, answers `403`; a path or name that names nothing, `404`; another method, `405`.
  Errors are written as the page's when the request accepts HTML, and as plain text otherwise.

## Examples

The files in [`ajax/`](ajax/) are the protocol's fixtures. The server's tests read them into `AjaxResponse`
(`crates/bails/tests/ajax_protocol.rs`), and the client's tests can use them as fake answers.

[`ajax/update.json`](ajax/update.json), the answer to a submit with an error in one field:

```json
{
  "v": 1,
  "state": "7f3a.4",
  "url": "/counter?s=7f3a.4",
  "updates": [
    { "id": "bails-count", "html": "<span id=\"bails-count\">5</span>" },
    { "id": "bails-form:name", "html": "<input id=\"bails-form:name\" name=\"name\" value=\"Ana\" aria-invalid=\"true\">" }
  ],
  "focus": "bails-form:name",
  "calls": [
    { "name": "scrollToTop" },
    { "name": "highlight", "args": ["bails-count", 300] }
  ]
}
```

[`ajax/head.json`](ajax/head.json), the answer that shows a data table the page did not have, with its style sheet
and its module:

```json
{
  "v": 1,
  "state": "7f3a.5",
  "url": "/orders?s=7f3a.5",
  "head": [
    { "kind": "style", "url": "/assets/table-5d41402a.css" },
    { "kind": "script", "url": "/assets/table-9e107d9d.js" }
  ],
  "updates": [
    { "id": "bails-orders", "html": "<div id=\"bails-orders\" class=\"table\" data-bails-widget=\"1\"></div>" }
  ],
  "calls": [
    { "name": "highlight", "args": ["bails-orders", 300] }
  ]
}
```

A data table's row action, which the table's script fires at the row's element with
`Bails.fire(row, 'action', { action: 'greet', key: '42' })`, and the client posts to the table's
`data-bails-on-action="/people?e=people.action"`:

```
POST /people?e=people.action
Bails-Ajax: 1
Content-Type: application/x-www-form-urlencoded;charset=UTF-8

bails-state=7f3a.4&bails-token=yED4Hs0n&action=greet&key=42
```

[`ajax/redirect.json`](ajax/redirect.json) and [`ajax/reload.json`](ajax/reload.json):

```json
{ "v": 1, "redirect": "/customers/42" }
```

```json
{ "v": 1, "reload": true }
```
