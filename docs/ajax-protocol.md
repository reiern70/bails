# The Ajax protocol, version 1

How the JavaScript client (#18) and the server (#10) talk: the markup the server writes, the requests the client
sends, and the answers it applies; the pushes the server sends over server-sent events (#13), in the same format; and
the client itself, where the application serves it and what it offers the page's own scripts, its topics and the
listeners of the calls among them (#152); WebSockets (#14),
over which a page gets the same pushes and sends its events, answered with the same answers; and the files an event has
the browser download without leaving the page (#179). The names are constants in `bails::ajax`, `bails::push` and
`bails::socket`, and the answer is `bails::ajax::AjaxResponse`.

## Markup

- An element that sends an event has one attribute per event, `data-bails-on-<event>="<url>"`:
  `data-bails-on-click`, `data-bails-on-change`, `data-bails-on-submit`. The URL is the server's business; the client
  only posts to it.
- A link of a page, an `<a>` whose `href` is its link URL with a key (see [Links](#links)), writes its event's URL once
  (#140): its `data-bails-on-click` has no value, and the event's URL is the one its `href` holds, the same URL without
  its `s` and with its `e` cut at the key's `~`, byte for byte the URL the attribute would hold:
  `<a href="/counter?s=…&amp;e=increment.click~<key>" data-bails-on-click>` posts to `/counter?e=increment.click`
  (`bails::ajax::link_event_url`; `docs/ajax/link-event-urls.json` holds examples both sides test). The client takes
  it so only from an `<a>` whose `href` is of the page's own origin and holds one `e` with a key; an attribute without
  a value on any other element, or on such an `<a>` without such an `href`, sends nothing, and the browser does with
  the click what it does without the client.
- A link's `href` and a form's `action` and hidden token fields are for a browser without the client (see
  [Pages without the client](#pages-without-the-client)); the client keeps them at the page's version.
- The client listens on the document, so the page needs no inline JavaScript and works under a strict Content Security
  Policy. It always listens for `click`, `dblclick`, `change`, `input`, `submit`, `reset`, `keydown`, `keyup`, `focusin`,
  `focusout`, `mousedown`, `mouseup`, `mouseover`, `mouseout`, `contextmenu`, `copy`, `cut` and `paste`, which bubble:
  for one of those it takes the closest element, from the event's target up, with that event's attribute; for a
  `submit`, from the button that submitted the form, when the form holds it. It listens, while they are captured, for
  `focus`, `blur`, `mouseenter` and `mouseleave`, which do not bubble: for one of those it takes the event's target, when
  it has the attribute (#186). It prevents the browser's default action for `click` on links and buttons and for
  `submit` on forms.
- For any other event the client listens only where an element asks (#1605): the element has `data-bails-listens`, the
  names of those events with a space between them, beside the attribute of each:

  ```html
  <details data-bails-listens="toggle" data-bails-on-toggle="/orders?e=more.toggle">
  ```

  - The event comes from the browser, or from a script's `dispatchEvent`, and its name counts with its case. One that
    bubbles goes from the closest element, from the event's target up, that names it; one that does not, from the
    target alone.
  - Its name is of ASCII letters, digits, `-`, `_`, `.` and `:`, so a component hears a library's `shown.bs.modal` or
    `item:moved` (#1632). The attribute and the URL hold it as it is, `data-bails-on-shown.bs.modal` and
    `?e=box.shown.bs.modal`: the event is what follows the first dot, as a component's path has none.
  - It is sent also when a script prevented its default action, as a script that accepts a `drop` must. The events the
    client always listens for are not.
  - The client follows the names as answers change the page: it listens for an event while an element names it.
  - Its listeners of `wheel`, `mousewheel`, `touchstart` and `touchmove` are passive, unless an element's calls have
    `pd` for that event.
  - The server gives `drag`, `dragover`, `mousemove`, `pointermove`, `pointerrawupdate`, `progress`, `resize`, `scroll`,
    `selectionchange`, `timeupdate`, `touchmove` and `wheel`, which a browser sends many times a second, a throttle of
    200 ms, the `tr` below, unless the component gives them one of its own.
  - An element that has an event's attribute and does not name the event leaves it to a script, which fires it with
    `Bails.fire`, as the widgets' `select` of a tab and `close` of a dialog: the browser's event of the same name is
    not sent. `AjaxAttributes::fired_by_script` asks for that.
- An element whose calls have attributes (#186) has `data-bails-ajax`: JSON of an object that holds, under each event's
  name, those of the event's calls that are not at the client's default, with the short names of the call's `attrs`
  (see [The page's scripts'](#the-pages-scripts)): data, never code.

  ```html
  <input name="q" data-bails-on-input="/search?e=q.input"
         data-bails-ajax="{&quot;input&quot;:{&quot;ch&quot;:&quot;search|drop&quot;,&quot;tr&quot;:{&quot;d&quot;:300,&quot;p&quot;:true}}}">
  ```

  - `ch` (string): the call's channel, `<name>|<kind>`, the kind `queue`, `drop` or `active` (see [Request](#request)).
  - `tr` (object `{ "id", "d", "p" }`): its throttle: the client holds the event for `d` milliseconds, and sends the
    newest of those that came meanwhile under the same `id`, by default the element and its event; with `p`, each
    event starts the delay again, a debounce.
  - `pd` (boolean): the client prevents the browser's default action of the event, of any event.
  - `sp` (string): how far the event goes once the element's call is queued: `bubble`, to the calls of the elements
    around it with the event's attribute too, each after the one inside it, as long as theirs say `bubble` as well;
    `stop`, the event stops at the document (`stopPropagation()`), so the window's listeners do not hear it;
    `stop-immediate`, and the document's listeners added after the client's neither (`stopImmediatePropagation()`).
    Without it, the call of the closest element alone goes, and the event goes on.
  - `rt` (number): the milliseconds after which the call, with no answer, is an error, in place of the client's
    `timeout`; `0` for no time limit. It bounds the call's download too.
  - `sel` (string): a CSS selector: the element takes the events of the children inside it that match it, the
    closest one from the event's target up, and of no other: the client sends the event with the field `bails-child`,
    the child's `id`, empty for one without: rows that are components carry theirs with `with_markup_id()` (#140). An
    event of no child that matches goes on to the element around it with the event's attribute. A selector the browser
    does not take matches nothing, which the client logs.
  - `ep` (array of `[name, value]` pairs of strings): parameters the call sends after the event's own fields, as a
    row's id on a button all the rows share (`AjaxAttributes::param`). A name may repeat; none is the client's own (see
    [Request](#request)), and a value has at most 4096 bytes: `param` panics at one that breaks either, a mistake of
    the code.
  - `dep` (array of strings): the names of the functions of the page's script, registered with
    `Bails.parameters(name, fn)` (see [The page's scripts'](#the-pages-scripts)), whose parameters the call sends after
    those: `fn(attrs)` runs when the call is queued, after its throttle and before its `init`, and returns an object of
    names and values, each a string or a list of strings. The client sends at most 32 such values a call, each a string
    of at most 4096 bytes, under a name not its own; it leaves out and logs any other, and those after the 32nd, and a
    function that is not registered, throws or returns no object, and the call goes on. The attribute names functions,
    never holds code: a strict Content Security Policy holds.
  - `f` (boolean): `true` for calls that send the fields of the form the element is in, or is, as its submit would
    but without its files and button, in place of the event's own fields (`AjaxAttributes::form_fields`): a
    validating form's calls. The call's attributes its listeners get hold the form's id in its place, as a submit's
    `f`. Or a string, the id of the form the calls submit, whose files they send too
    (`ComponentExt::submit_on`, #1154).
  - `sr` (boolean): `true` for calls that send the fields of the controls inside the element, or its own when it is a
    control, without a form (#1595, `AjaxAttributes::element_fields`): a filter bar's calls. A form's fields go in
    place of them, in a submit or with `f` inside a form.
  - `i` (string): the id of an element, rendered with `hidden`, that shows the call waits or is on its way, in place
    of the veil: the client takes away its `hidden` from the moment the call joins the queue until it is done, and puts
    it back once no call of it waits, and marks the call's element `aria-busy="true"` meanwhile. The call shows no
    veil, and the page is not `bails-busy` for it. An indicator an answer renders again comes back with its `hidden`,
    so it sits outside what the calls update.
  - `nv` (boolean): `true` for calls that neither mark the page busy nor show a veil (#487, `AjaxAttributes::no_veil`).
  - `v` (array of strings): the ids of at most 16 elements the calls veil in place of the page (#784,
    `AjaxAttributes::veil`). The page's veil shows when it has none of them.
  - `cu` (boolean): `true` for calls that abort a form's upload on its way and then go first (#804,
    `AjaxAttributes::cancels_upload`).
  - `bu` (boolean): `true` for calls that go beside a form's upload on its way, without waiting for it or showing a veil
    (#804, `AjaxAttributes::beside_upload`).

  A component sets them with `ComponentExt::ajax_attributes(events, attributes)`, and the application's listeners
  change them for every event of every page (see [The application's](#the-applications)).
- An element whose component has a timer (#186, `ComponentExt::on_timer`, `self_updating`) has
  `data-bails-on-timer="<url>"`, the URL of its event `timer`, and `data-bails-timer="<milliseconds>"`, its interval, at
  least 100, while the component is enabled and the timer runs (`Timer::when`). The client starts one timer for each
  such element the page shows, after it loads and after each answer and push it applies: it sends the element's
  `timer` an interval after the timer started, then an interval after each tick's answer, so no tick waits behind
  another. A tick is an event as the others: it waits its turn in the queue, with the state token of the answer before
  it, it goes as its element's Ajax attributes say, and it shows no veil. A tick that waits when its element leaves
  the page or loses its timer is not sent. The timer stops when an answer takes the attribute away or the element out
  of the page, starts anew when the interval changes, and stops for good when a tick fails; it waits while the
  browser hides the page (`document.hidden`), and the tick it missed goes once it shows it again; it stops when the
  page goes away or the client stops. A tick is a request with the session's cookie, so a page whose timer runs keeps
  its session alive while the browser shows it; hidden, it sends none, and its session ends after its timeout as any
  other, after which the next tick loads the page anew. A tick the server gets once the timer stopped, sent before the
  answer that stopped it, runs no handler. The server does not hold the client to the interval: a script can send
  `timer` as often as any other event, so what limits an application's requests, as the examples' site's limit per
  address (#204), limits its ticks too. A tick whose handler leaves the page's state as it was and tells nothing, on a
  page that shows no message, saves no version: the store keeps the one the page shows, which neither expires nor fills
  the store's versions of the page while the timer ticks, and the answer goes on with its token (#218); a tick that
  changes it saves one, as every event does.
- A form that checks its input as the user types (#186, `Form::validating`) has `data-bails-on-input="<url>"`, the URL
  of its event `validate`, and the attributes of a debounce of 300 ms and `f` for `input`, which its own attributes for
  `input` replace. The `input` of each of its fields, which bubbles up to it, goes once the user stopped typing, with
  every field of the form but the files. The form converts and checks them as a submit does, those of the forms inside
  it and its own validators too, but takes nothing: the state stays as it was, each field it refuses gets its message
  and every field keeps the input it was sent, as after a refused submit, and the form's handler adds the components
  that show them; the page is kept, whatever it adds. A field with an `input` attribute of its own sends its own event
  instead, as the closest element's call goes. A field's `on_change` is `on_update` of `input`, with a debounce of
  300 ms on a control one types into, an `<input>` that takes text or a `<textarea>`, and none on the others, which
  the browser fires `input` for once a choice changed.
- A group of choices (#211, `RadioChoice`, `CheckBoxMultipleChoice`) is a `<div>`, a `<fieldset>` or a `<span>` with
  `role="radiogroup"` or `role="group"`, unless it has a role of its own, that holds a `<span class="bails-choice">`
  for each choice: its `<input type="radio">` or `<input type="checkbox">` of the id `<the element's id>.<n>`, under
  the field's name, and its `<label for>`. A required group of radio buttons has `aria-required="true"`, and a refused
  group `aria-invalid="true"` and the class `bails-invalid`.
- A `RadioGroup` or a `CheckGroup` (#946) is an element of the page's own around inputs placed anywhere in it. Each
  input is sent under the group's name, with its path from the group as value (`rows:7:pick`), never the value it
  stands for; the server looks it up among the inputs the page shows. A `FieldPanel` (#948) has inputs of its own
  names. A change of any field inside a group or a panel sends the whole value of its `on_update` or `on_change`.
- An element whose component asks what the browser tells of itself (#186, `ComponentExt::on_client_info`) has
  `data-bails-on-client-info="<url>"`. The client sends that event once the page shows the element, when the page loads
  or an answer adds it, without the veil, by Ajax, or over the page's socket once it opened; once while the page is
  shown, so an answer that renders the element again does not send it again. The browser's own events never send it.
- A form inside another form is a `<div>` with `data-bails-on-submit` in the outer `<form>` (#142), as HTML has no form
  inside a form. A submit with one of its buttons goes to it, with the fields of the whole `<form>`, which are named
  after their paths from the outermost form, so they keep apart. Enter in one of its text fields goes to it too: the
  client prevents the browser's submit of the outer `<form>`, which would go with that form's first button, and
  submits the inner form with its first button, or without one when it has none.
- A form with a default button (#947, `Form::default_button`) writes a `<button type="submit">` before its other
  controls, off sight and out of the Tab order, with the name, value, `form…` and `data-bails-…` attributes of the
  named button: it is the form's first button, so Enter presses it, and the server sees a press of the named one.
- An event the browser does not have, such as a data table's row action (#62), is fired by a script with
  `Bails.fire(element, event, fields)` (see [The client](#the-client)): its name is any of ASCII letters, digits,
  `-`, `_`, `.` and `:`, and the element, or the closest one around it, has its attribute, `data-bails-on-action`.
- The page's `<head>` holds `<meta name="bails-state" content="<state token>">`, the token of the page's state with
  the id of its render (see [Each render's events count once](#each-renders-events-count-once)), and
  `<meta name="bails-token" content="<request token>">`, the session's token against cross-site requests, masked
  with a pad of the answer's own (#210, see [Compression](#compression)). The client's
  `<script>` follows them (see [The client](#the-client)), with the nonce of the page's Content Security Policy,
  `nonce="<nonce>"`, when it has one (see [Content Security Policy](#content-security-policy)).
- The page of an application that takes WebSockets (#14) holds after them `<meta name="bails-socket"
  content="/_bails/socket">`, the path of its socket (see [WebSocket](#websocket)).
- The page of an application served under a base path (#199) holds after them `<meta name="bails-base"
  content="/shop">`, the base path, which the paths of the client's own requests are below (see
  [Under a base path](#under-a-base-path)). A page at the site's root has no such element.
- A page that has calls to make once it has loaded, those an event kept for the next page the browser shows (#63), holds
  them after the tokens as JSON, `<meta name="bails-calls" content="[{&quot;name&quot;: ...}]">`, the same
  `{ "name", "args" }` objects as an answer's `append`: data, not code. A page without such calls has no such element.
- A page whose second tab goes elsewhere (#180, `AppBuilder::duplicate_tabs`) holds `<meta name="bails-page"
  content="<public id>">`, its instance's public id, and `<meta name="bails-away" content="<url>">`, where the client
  sends a second tab that shows it (see [A page in a second tab](#a-page-in-a-second-tab)). A page whose duplicates
  stay (`DuplicateTabs::Allow`) has neither.
- After the client come the page's head items, each once: the application's (#182, `AppBuilder::head`), then those
  the page's components asked for (#60), in the order first asked, then the application's that go after them, as the
  application's decorators (`AppBuilder::head_decorator`) left them. A style sheet is
  `<link rel="stylesheet" href="<url>" data-bails-head="<url>">`, a module
  `<script type="module" src="<url>" data-bails-head="<url>"></script>`, a classic script has no `type`; a link is
  `<link rel="<rel>" href="<url>" data-bails-head="<rel> <url>">`, a meta element `<meta name="<name>"
  content="<content>" data-bails-head="name <name>">` (or `property`, and `property <property>`). They may carry
  `defer`, `async`, `media`, `integrity`, `crossorigin` and a preload link's `as`; scripts, style sheets and preload
  links carry the page's `nonce` too. `data-bails-head` holds the item's key, so the client knows what the page has: for
  a style sheet with a name (`HeadItem::named`), `style <name>` in place of its URL (#1606).
  They are URLs of the web, `http` or `https` or relative, and typed values, never inline code. Modules are deferred,
  so they run once the page is read, and find the client. The items a decorator moved to the end of the `<body>` are
  written before its last `</body>`.
- An element carries its component's markup id, `id="<markup id>"`, its path with the prefix `bails-`, as in
  `bails-form:name`, only where it is needed (#140): on the components an Ajax answer updates or focuses, or that
  another element points at. Those are forms and fields; the components that render a placeholder, which while hidden
  render a placeholder element with the same id; a `FeedbackPanel`; the components that render themselves again, a
  data table, or one with `self_updating`; one with a handler of a download's outcome or of the client's information;
  one whose render asks for its markup id before it writes its tag; and the components the application declares with
  `with_markup_id()`, as Wicket's `setOutputMarkupId(true)`. An id written in the template is the element's, in place
  of the markup id. Any other element carries no id of Bails': labels, containers, a list's rows, links and buttons.
  Which elements carry one depends on the components and their markup alone, so a component's update has the id its
  element has in the page.
- An update or a focus names an element by its id, so a handler may add or focus only a component whose element
  carries one. In development, one that has none is an error that names its path, its type and its place in its
  template. In production, an update of it updates the nearest component around it that has an id, or renders the
  whole page when none has, and a focus focuses nothing; the server logs a warning, once for each place in a template.
- An element with `bails:enclosure` (#158), which shows while a component inside it is visible, has the id written in
  its template, or `id="<markup id>~enclosure"`, its child's markup id followed by `~enclosure`, as in
  `bails-page:email~enclosure`. While its child is hidden it renders `<template id="…" data-bails-placeholder>` with
  that id. Ids hold `:` and `~`, so a script finds them with `document.getElementById`, or `CSS.escape` in a selector.
- An element whose component subscribes the page to topics (#13) has `data-bails-push="<token> <token>"`, a token per
  topic, `<topic>~<page>~<mount>~<params>~<signature>`: the topic, 1 to 200 ASCII letters, digits and `-_.:/@`; the
  page instance, as 16 hexadecimal digits, followed by `k` when the store kept the page's session when it rendered;
  the page's mount (#297), 16 hexadecimal digits of a SHA-256 of the page's type name and the path it is mounted at;
  the parameters the page gave for the state it rendered (#297), `n` when it gave none, otherwise `p` and their
  URL-encoded pairs in URL-safe base64 without padding, at most 2048 characters in all; and a signature of all four
  for the session (see [Push](#push)). The type name is Rust's `std::any::type_name`, which a new compiler may write
  otherwise: the mount changes then, and the pages open across that deploy reload once. A page whose parameters take
  more than 2048 characters gets no token, and its components no `data-bails-push`. When the component runs a handler
  for the pushes that fire a topic, the element also has `data-bails-on-push="<url>"`, the URL of its event `push`.
- An element whose Ajax calls have listeners in the page's scripts (#152) has
  `data-bails-call-listeners="<name> <name>"`, the names of the Ajax call listeners the scripts register with
  `Bails.ajaxCallListener` (see [Listeners](#listeners)): ASCII letters, digits, `-`, `_` and `.`.
- An element whose content a component draws itself in the browser, such as a data table's rows or a drop-down's list
  (#23), has `data-bails-widget="<version>"`. An update leaves such an element alone, its attributes and its content,
  while the version stays the same, and replaces it whole when the version changes or the attribute goes: it is never
  morphed. The server changes the version when what it wrote of the element changes, such as the widget's options.
- A `<progress>` inside a form that shows how much of the files of its Ajax submit went (#177, `UploadProgress`) has
  `data-bails-upload-progress` and `hidden`: the client shows it while the form's files go, sets its `max` to the
  body's bytes and its `value` to those sent, and hides it again when the answer came, or the call failed.

## Request

- `POST` to the URL of the attribute, with the header `Bails-Ajax: 1`.
- The body is `application/x-www-form-urlencoded` and always holds `bails-state` and `bails-token`, with the
  client's current values. Besides:
  - `submit`: the form's fields, as the browser would send them, and the name and value of the button that submitted
    it. A file input that holds no file sends nothing.
  - a `submit` whose form holds a file (#66) goes as `multipart/form-data` instead: `bails-state` and `bails-token`
    first, then the form's fields in the order of the form, each file a part with its file name and type, then the
    button. The server reads the body as it comes and checks the request token before a file's first byte goes
    anywhere. The file of a file field (#177) comes under its control's name, `photo~<limits>.<page>.<mac>`: the
    field's limits (`<size>-<files>-<total>-<kinds>`, in decimal, `0` for none), its page instance in 16 hexadecimal
    digits, and an HMAC of the session's key, the page, the field's name and its limits. The server keeps the file
    itself as its bytes come, and refuses it, as the field's error, once it passes the limits or its first bytes show a
    kind the field does not take, or when the grant is changed or another session's (`file-grant`); the field's input
    is a random id the server gave the file. A grant of another page of the session is refused (`403`). Any other file
    goes to the application's `FileParts`, whose text is the field's input in place of the file; a file it refuses is
    the field's error. Its fields together are within the application's body limit, its files within its file limit,
    and their number within its file count limit (`413` past any), and a file before the request token is refused
    (`403`). The parser takes the body 8 KiB at a time; the headers of a part are within 8 KiB (`413`), a file's name
    within 1 KiB (`400`), the boundary within RFC 2046's 70 characters (`400`), and a part that is a `multipart/mixed`
    body of its own is refused (`400`) (#178). The client sends it so whatever the form's `enctype`; the form has `enctype="multipart/form-data"` all
    the same once a field in it takes files, for a browser without the client (#124). The client sends it by
    `XMLHttpRequest`, which tells how much of the body went, where `fetch` tells nothing (#177): it publishes
    `/ajax/call/progress` (see [The page's scripts'](#the-pages-scripts)) as the bytes go, and shows the form's
    `<progress>` elements with the attribute `data-bails-upload-progress` (`UploadProgress`) while they go, filled to
    the bytes sent, then hides them again; the veil waits meanwhile, while the form has such an element, until the
    last byte went.
  - `change` and `input` on a form control with a `name`: that control's name and value; for a check box or a radio
    button, those of every enabled one of its name, in its form, that is checked, as a submit sends them, and nothing
    when none is (#211), so the event of a group of check boxes brings the group's whole value.
  - a call whose `f` is `true` (#186): the fields of the form its element is in, or is, as a submit sends them but
    without its files and button, in place of those above.
  - a call whose `sr` is `true` (#1595), when no form's fields go: the fields of the named controls inside its element,
    itself among them, in the order of the page, in place of those above. As in a form, a disabled control or option, a
    box that is not checked, a button and what a `<datalist>` holds send nothing; nor do file inputs.
  - an event a script fires with `Bails.fire`: the fields it gives, in their order.
  - `client-info` (#186): what the browser tells of itself, each field left out when the browser does not tell it:
    `time-zone`, the IANA name of `Intl.DateTimeFormat().resolvedOptions().timeZone`; `utc-offset`, the minutes east of
    UTC, `-new Date().getTimezoneOffset()`; `language`, once for each of the first 8 of `navigator.languages`;
    `screen-width` and `screen-height`, `screen`'s; `window-width` and `window-height`, `innerWidth` and
    `innerHeight`; `pixel-ratio`, `devicePixelRatio`; `dark` and `reduced-motion`, `true` or `false`, whether the user
    prefers a dark colour scheme and reduced motion; and `touch`, whether `navigator.maxTouchPoints` is more than 0.
    The server keeps each that fits, in the session, and leaves the others out (`bails::client_info`).
  - `download-failed`, which the client sends itself when a download failed (see [Downloads](#downloads)): `status`,
    the status of the download's answer, `0` for none, and `text`, the failure's text.
  - `keydown`, `keyup` and `keypress` (#1857): `bails-key`, the key as `KeyboardEvent.key` names it, and
    `bails-modifiers`, those of `ctrl`, `shift`, `alt` and `meta` held with it, in that order, separated by spaces, empty
    for none. The server reads a key of at most 32 bytes, `EventContext::key()`. An event a script fires with
    `Bails.fire` brings none.
  - an event an element took through its child selector (#186): `bails-child`, the child's `id`, after its own fields.
  - an element's parameters (#186): those of its `ep`, then those of the functions of its `dep`, after the event's own
    fields and before `bails-child`, in order.
  - other events: nothing more, as `downloaded`, which the client sends itself once a download came, and a timer's
    `timer` (#186).
- One request at a time per page; the others wait in a queue, in order. Each goes once the answer to the one before
  it has been applied, with the state token of that answer. The fields are read when the event happens, the tokens when
  the request goes.
- When the last request that waits is an `input` or `change` of an element, a newer one of the same element and event
  takes its place, so typing sends the last value only. A form's `submit` is dropped while another of the same form waits or is on its way: the guard
  against double submits.
- A call's channel (#186), its `ch`, chooses which of its calls the client drops before they go, once the call's
  `init` ran: in a `queue` channel, every call waits its turn, as without one; in a `drop` channel, a call takes the
  place of the calls of its channel that wait, which are not sent; in an `active` channel, a call is not sent while
  another of its channel waits or is on its way. A dropped call has its `dropped`, then its `done`. Every channel goes through the page's
  one queue, with the calls of no channel: Wicket sends the calls of different channels at once, Bails does not, as
  each request goes with the state token of the answer before it, so it acts on the version the page shows and a
  render's events count once (#176).
- A throttle (#186), its `tr`, holds an event before it joins the queue, and before its `init`: an event held that a
  newer one replaces has its `dropped` alone (#1608). The fields are read when an event happens, so the call sends what the last
  one read. A script's event, `Bails.fire`, is held by its element's throttle and goes through its channel too.
- A call's parameters (#186), of its `ep` and its `dep`, never take the names of the client's and the server's own
  fields and parameters: a name that starts with `bails-` (`bails-state`, `bails-token`, `bails-child`), the URL's
  and the socket's `e`, `s`, `k`, `r`, `t` and `c`, and a name that holds the `~` of a file field's grant
  (`bails::ajax::is_reserved_param`). The server reads its own from their places alone: the tokens, the first of the
  body; the child, `EventContext::child()`. A handler reads a parameter with `EventContext::param::<T>(name)`, the
  first of the body's, or `param_values::<T>(name)`, each, typed with `FromStr`: a value longer than 4096 bytes, or
  no `T`, is an error of kind `BadRequest`, which the handler passes to `EventContext::fail(error)`, and the answer is
  `400`, as for any other request the server refuses, whose text tells why only in development, and the state stays
  as it was. A longer value, such as a WebRTC description a script gives `Bails.fire`, which sends it whole, is read
  with `EventContext::params().get(name)`, which only the body's limit bounds (#1863). A name of Bails' own is an
  error of kind `Internal`. A parameter is the user's input: the browser could send any.

## Answer

`200` with `Content-Type: application/json`, an object with these keys; all but `v` may be missing:

- `v` (number): the protocol version, `1`. A client that does not know the version reloads the page.
- `redirect` (string): go to this URL, and apply nothing else. The server sends a path of the application's, or
  another site's URL written whole, `https://…`, of an origin the application lists with
  `AppBuilder::redirect_origins`, as it was parsed (#374), never one a browser takes for another host's without a
  scheme, `//…` or `/\…` (#339), nor one of what is not a page, `javascript:` or `data:` (#372), in an answer or in a
  push, whichever code of the application's set it; the client goes nowhere for
  such a URL, nor for any whose scheme, resolved against the page, is not `http:` or `https:`, applies nothing else of
  the answer and logs an error. To another origin, the client first adds `<meta name="referrer" content="no-referrer">`
  to the page, so the other site gets no `Referer`, as with the `303` without the client (#372).
- `reload` (boolean): when `true`, reload the page and apply nothing else; the answer when the page's state has
  expired. The page's URL then answers with the "page expired" page, or with the page started again when the
  application recreates expired pages (`ExpiredPages::Recreate`, #184).
- `state` (string): the page's new state token, with the id of the answer's render, for the `bails-state` meta element
  and the next request, and for the links and forms that work without the client (see
  [Pages without the client](#pages-without-the-client)).
- `url` (string): the page's new URL, which replaces the current entry of the history (`history.replaceState`), so
  reloading and bookmarks show this version: the page's URL with the version's token in `s`. When the page gives the
  parameters of its state's URL (`Page::params`, #65), such as the tab chosen, it is the URL of those parameters, so
  the address bar follows what the page shows; else the one the page was opened with. An answer of the version the page
  shows already, as of an event that changed nothing, has neither `url` nor `base`, and the address bar stays (#1862).
- `base` (string): in place of `url` when the version's token is longer than 64 characters, as one that holds the state
  itself (#999), so the answer holds it once: the same URL without `s`, to which the client adds, as the last parameter,
  the token of `state` up to its last `~`.
- `mark` (string): the page's push mark (#139), when the components the answer updates subscribe the page to topics.
  A page that rendered without subscriptions has none, and takes this one for the `bails-push-mark` meta element, so
  its connection [catches up](#catching-up) from it; a page that has one keeps it.
- `head` (array of `{ "kind": "script" | "style" | "link" | "meta", ... }`): the head items of the components the answer
  updates (#60), each key once, in the order first asked, with the application's before and after them (#182), as the
  application's decorators left them; the server sends them whether or not the page has them. A script or a style sheet
  has its `url`, and a style sheet may have a `name`; a link has its `rel` and `url`, and a preload link its `as`; a
  meta element its `name` or `property`, and its `content`. They may have `classic`, `defer`, `async` (`true`),
  `media`, `integrity` and `crossorigin` (`"anonymous"` or `"use-credentials"`), and `body` (`true`) for an item at the end of the `<body>`. The client adds
  to the page's `<head>`, or to its `<body>` for `body`, those whose key no element's `data-bails-head` names, as the
  page writes them, with the page's nonce on scripts, style sheets and preload links. It waits until each script and
  style sheet has loaded, or failed to, before it goes on. A script of the page's own origin that the network lost, on
  the page or in an answer, is asked for again up to four times within some seconds (#1713), at its URL and then with a
  fragment, as a browser may not fetch a module's URL again once it failed; not one the server answered with an error.
  Its element is replaced each time, and the answer, and the calls of the page, wait for it. It skips an item of a kind it does not know, and one whose
  URL is not `http` or `https` as the page's address resolves it. Of the elements the page has, it changes two kinds
  alone (#1606):
  - A `<meta>` of the item's key gets the item's `content`; its other attributes stay. One whose name begins with
    `bails-` is never changed.
  - A style sheet of the item's `name` and another URL is replaced: the client puts the new one after it, with its own
    `integrity`, and takes the old one out once the new one has loaded. One that fails to load is taken out instead, so
    the page is never without style.

  An item with `keep` (`true`) changes neither, and is only added to a page that lacks its key. The server marks so
  each `<meta>` and named style sheet that the application or a decorator brings to every answer, unless a component
  the answer updates asked for the same key. Otherwise they would undo what a component asked for in an earlier
  answer.
- `prepend` (array of `{ "name", "args" }`): before the updates are applied, once the `head` items have loaded, call
  these functions in order, as `prepend` (#186, `EventContext::prepend_call`), while the elements the updates replace
  are still in the page: what a list was scrolled to, an animation that ends before an element goes. The updates wait
  for the promises the functions return ([Calls that take time](#calls-that-take-time)).
- `updates` (array of `{ "id", "html" }`): in order, the element with markup id `id` becomes `html`, its new outer
  HTML with the same id. The client morphs the element into it, keeping the focus, the caret and typed input where the
  element stays. An id that is not in the page is skipped. Elements are matched by their `id`, and otherwise by their
  place and tag; the `data-bails-widget` elements as the markup says. [How an Ajax answer updates the
  page](updates.md) says what an update keeps and what it does not, and how it compares with Wicket's replacement.
- `focus` (string): the id of the element to focus once the updates are applied: the component's own, or that of the
  form control inside it, as of a drop-down the server draws, which a label of the component names too (#1843).
- `append` (array of `{ "name", "args" }`): once the updates are applied, in order, call the functions the application
  registered with the client under these names, with these arguments (`args` may be missing: no arguments). The server
  never sends JavaScript to run, which a strict Content Security Policy would block. The page's next request waits for
  the promises they return.
- `download` (object `{ "url", "mode", "id", "key" }`): once the calls are made, download the file at `url`, a one-time
  URL, without leaving the page (#179); see [Downloads](#downloads).
- `debug` (object `{ "state", "session", "version" }`): what the debug bar shows of the page after the event (#184,
  see [Development aids](#development-aids)): the bytes of the page's version as the store keeps it, the bytes of the
  session's data, and the version's number. Only an application in development mode that shows the bar sends it; the
  client applies nothing of it.

The client applies them in this order: `redirect` or `reload`; then `state` and `url` or `base`; then `head`, waiting for its
items to load; then `prepend`, `updates`, `focus` and `append`, so the components find their scripts and style sheets;
then `download`.

The server (#10) answers an event whose handler adds components, moves the focus, calls a function, or is an Ajax
behavior (`ComponentExt::on`) with `state`, `url` when the page changed, and those `updates`, the `head` items of the
components they render, `focus` and `append`: the rest of the page stays as it is. A row of a list the
handler named that is gone once the page's data is loaded for the answer, as another user deleted it, is left out
(#1866).

A handler may also ask for a call that follows the browser to the next page it shows (#63,
`EventContext::call_on_next_page`), such as a notification of what it did. An answer that keeps the page makes it with
the others, in the order they were asked for. An answer that sends the browser to a page, `redirect` or a `303`
without the client, leaves it in the session, and the page the browser loads next holds it in its
`<meta name="bails-calls">`. The page makes it once: loaded again, it holds no such calls. An answer that keeps the
page also makes, first, the calls the session kept for the next page. A component the handler hid is updated to its placeholder. An
update of a component inside an enclosure updates the enclosure's element instead, when it is the enclosure's child or
inside it, so the enclosure shows or hides with it; an enclosure written as `<bails:enclosure>`, which has no element,
updates the closest component around it, and at the page's own level the page itself, answered as below (in
development, an error that names the enclosure's place in its template). An update of a component inside a hidden
enclosure updates nothing. An
event whose handler asks for none of that, or adds the page itself, is answered with `redirect` to the page's new
version, which the browser loads whole, as it does without JavaScript; so is one whose handler sends the browser to
another page, and one whose handler logged the user in or out, which gives the session a new id and the page new tokens,
or changed the language (#28). A state that is gone is answered with `reload`.

Any other status, or no answer at all, is an error: the client leaves the page as it is, drops the requests that wait,
takes the veil away and shows a message.

A handler, a page's `init`, `load` or `build`, a listener or a resource that panics is answered as an internal error
(#156): `500`, with the text `Internal Server Error`, which in development adds the panic's message and location. The
page's state is not stored, so the page goes on from the version it had; the session the request changed is not kept,
and what the handler pushed is not sent. A program built with `panic = "abort"` cannot catch a panic: its connection
drops, which the client takes as no answer.

### Calls that take time

A function that `prepend` or `append` calls may return a promise, and the client waits for it (#1604), as Wicket's
`suspendCall` has it wait. An element so fades out before the update that replaces it:

```js
Bails.register('fade-out', (id) =>
    document.getElementById(id)?.animate({ opacity: 0 }, 300).finished);
```

- The next call of the list waits for the promise. After `prepend` the updates wait too, and after `append` the page's
  next request.
- The calls of one list wait together for at most the request's timeout, its `rt` or else the client's `timeout`; `0` is
  no limit. Past it, the client logs the name of the function that did not end, and makes the calls left without
  waiting for any.
- A promise that is rejected is logged, as a function that throws is, and the rest of the answer is applied.
- The same holds for a push and a lazy panel's answer, with the client's `timeout`. The calls a page makes once it has
  loaded (`bails-calls`) wait for one another, and nothing else waits for them.

The function must not wait for a request of the page itself: that request waits for the function, until the timeout.

## Each render's events count once

The state token a page's events bring (#176), in its `bails-state` meta element, its forms' hidden `bails-state`, its
links' `s` and each Ajax answer's `state`, is the version's token, `~`, and the id of the render: 32 characters of
base64url, 8 bytes of an id, when the render was made, in milliseconds, and 20 random bits (#218), never the same in two
renders a server makes in one millisecond (#388), and 16 of an HMAC, made with the application's secret, of the
session's key, the version's token and the id. Each render of a page has an id of its own: the page loaded, reloaded or
shown again by the back button, and each Ajax answer that keeps it. The address bar, an answer's `url` and the
resources' URLs hold the version's token alone, so a reload, a bookmark or a copied URL renders the page anew, with a
new id.

The server checks the id first, then the link's key or the request token, then that the event's component is there,
visible and enabled; then, before the handler runs, it spends the render. An event of a component the page hides, as
one whose data changed since the page was shown, runs nothing and spends nothing, and the answer is the page as it is
now (#1851): a `303`, or `redirect`, to the version it came from. One of a disabled component, or of one the
application's access rule or a `ConfigureListener` hides, is `403`. The render's first event runs, and makes a
version with a number higher than every one of the page's: two events from two renders of one version, as after the back
button or in two tabs, make two versions, and neither overwrites the other. A first event whose handler leaves the
page's state as it was and tells nothing, on a page that shows no message, makes none (#218): the store keeps the
version it came from, and the answer goes on with its token, no `url` (#1862), and a new render. A later event of the same
render, a form or a link sent twice or an Ajax event sent again, runs no handler: the server waits for what the first
made, for up to `AppBuilder::stale_wait`, 10 seconds by default, holding no lock and no connection to the store, and
answers as the first did: a `303`, or `redirect`, to its version, or to where its handler sent the browser, another page
or another site. A first event that takes longer gets the browser to a copy of the page as it was, saved as a version of
its own, with the warning "Your earlier request is still being processed." (the text `still-processing`), from which the
user may send the event again. A failed event runs again only when nothing of its handler was saved: one that failed
before it saved its version, in its handler or before it, with an error, a panic or a refused input, leaves the page as
it was as its version, marked as failed, and a later event of the render finds it at once and runs, as a try again, so
after the error the page goes on as before. Only a submit with files sent again, which stopped before its files, goes to
the page as it was. One that failed after it saved its version, as while its Ajax answer was made, did its handler's
work: the next event of the render goes to that version, which the browser loads whole. A render's id that is missing,
that is not the session's or that was forged is `410`, or `reload` to the client, as a page whose state is gone: so is a
page whose session a login in another tab renewed. So is a render that may have been forgotten (#218), as a render's id
tells when it was made: one made longer than `AppBuilder::state_ttl` ago, or later than that from now, or one the store,
or the server's memory, does not remember that was made no later than the newest render of its page it forgot for their
number.

A browser that sends a form again before the first answer came drops the first request, and a server cancels what a
dropped request was doing. An event whose render was spent runs to its end all the same, so the one sent again finds
what it made: `bails-axum` runs each request that may send an event on a task of its own, in the request's tracing
span, which the application detaches from the connection once the render's id was checked and the render spent, up to
`AppBuilder::detached_events` at once, 256 by default. Past that, an event stops with its connection, as any request,
and the one sent again gets the copy after the wait.

A resource's `POST` spends no render of the page's: each makes a version of its own, whose state token, with a new
render's id, comes in `Bails-State`. A `multipart/form-data` submit whose `bails-state` comes before its files, as the
client and the forms send it, spends its render before it reads the first file: one sent again ends there, and no file
of it is written.

The client sends each render once: one request at a time, each with the state token of the answer before it, and the
event a push fires (#13) after the answer to the request on its way.

This guards against a double submit, not against a replay: a store keeps a page's last 64 spent renders, and the
application, for a store that does not spend them, as the `SealedStore`, the last 16 of each session and 10 000 in all,
in each server's memory, or each for the state's time to live in a `SpentSet` the servers share (#198). The guards against requests from other sites stay the request token, the links' keys, the
checks of `Origin` and `Sec-Fetch-Site`, and the session cookie's `SameSite`.

## Compression

A page or an Ajax answer may be compressed on its way, by a proxy or a layer of the application's. So that a compressed
answer that reflects what an attacker chose gives away none of Bails' secrets (BREACH, #210), each answer writes those
that hold for the whole session with random bytes of its own, drawn from the operating system's generator; an answer
for which it gives none fails with `500`:

- The request token, in the `bails-token` meta element and the forms' hidden `bails-token`: 43 characters of
  base64url, 32 bytes, a random pad of 16 bytes, then the first 16 bytes of the session's HMAC XOR the pad. All the
  places of one answer hold the same; each answer has its own pad. The server takes exactly that form, decodes it
  strictly, XORs the halves and compares the result with the HMAC in constant time; it refuses the unmasked token of
  the pages before #210, `403`. The client sends the token as the page holds it, in a field, the `Bails-Token` header
  or a socket's frame, and never reads it.
- The links' keys (see [Links](#links)): each answer makes its links' keys with a random nonce of 6 bytes, the same
  for all the links it writes, which each key carries first.

What a page holds of its instance, as the push tokens, the push mark, the page's public id and the file fields'
grants, is new with each fresh visit, and lets no request go on its own. The client compares the push tokens and the
public id from one answer to the next, so they stay the same over the answers of a page instance. `docs/hosting.md`
says what is left to the application.

## A page in a second tab

A page instance belongs to the browser tab that opened it (#180). A duplicated tab, or a page's `?s=` URL opened in a new
tab or window, would show the same instance: both tabs would number its versions, spend its renders and get its pushes.
With the client, the second tab finds out as it loads, before it sends any event, and goes elsewhere. Without the
client nothing is found out, and each render's events still count once (see above).

The server writes two meta elements into each page (see [Markup](#markup)), unless the application or the page keeps
duplicates (`DuplicateTabs::Allow`):

- `bails-page`: the instance's public id, 22 characters of base64url, the same over its versions: an HMAC of the
  session's key and the instance, with a key derived from the application's secret for this purpose alone. It tells
  nothing of the instance, the state or the session, and differs in each session.
- `bails-away`: where a second tab goes. By default (`DuplicateTabs::Home`) the application's home page; with
  `DuplicateTabs::Recreate`, the page's bookmarkable URL, without `s`, a fresh visit that makes an instance of its own;
  and the latter for `Home` too when the application has no home page, or its URL listeners fail to write it. It is
  written as every URL of Bails, as the URL listeners map it, with the language the page's path began with (`/es/`),
  and escaped. The client follows it only when it is of the page's own origin.

Each top-level document of the client keeps, in the tab's `sessionStorage` under `bails-tab`, `{ "id", "pages",
"doc" }`: the tab's random id, the public ids of the last 64 instances the tab opened, and the id of its document that
started last. A frame takes no part: it shares the tab of the page around it. The documents of the origin speak on a
`BroadcastChannel` named `bails-tabs <origin>`, or, where there is none, through the `storage` events of the key
`bails-tabs` of `localStorage`, which a document writes and takes out again at once. A message is
`{ "v": 1, "t", "tab", "doc", "born", "page"?, "to"? }`: random ids, the document's `performance.timeOrigin` and a page's
public id, never a state token, the request token or anything of the session.

- A document starts: it tells the others with `hello`, its tab's id and its page.
- A document answers with `here`, to the `hello`'s `doc`, when the `hello` holds its tab's id, or names a page of its
  tab's, or, while both wait, the page it shows itself; it names the page when its tab has it, or shows it. A document
  that another of its tab followed, as a reload, answers no more: the tab's storage names the newer.
- Of two that both wait and hold one id or show one page, the older (`born`, then `doc`) answers, and the newer, which
  hears the older's `hello`, takes itself for the copy.
- A document answered for its tab's id is a copy of another tab, as a duplicated tab or a window opened without
  `noopener` is, which copy the opener's `sessionStorage`: it takes an id of its own, with none of the other's pages.
  One answered for its page shows a duplicate.

A page opened without its state token, a fresh visit, is the tab's own at once: its instance is new. One opened with
it, `?s=`, a reload, the back button, a bookmark, waits 150 ms (`TAB_CHECK_WAIT`) for an answer: its events, its calls,
its connection for pushes and its timers wait meanwhile, and go once it is the tab's own, when no answer came. A page
shown again from the browser's cache asks again, as the tab's documents close their channel while the browser hides
them. A reload or the back button are never a duplicate: their earlier document is gone, or followed by the new one in
the same tab, and no other answers. A page that no live tab has is the tab's own too, whether the server made it in this
tab, as a page started again after its state expired (#184), or a tab that had it was closed. An answer that comes
later than the wait still makes the page a duplicate.

A duplicate drops the events that wait, closes its connection, stops its timers, publishes `/tab/duplicate` with the
URL it goes to (see [Listeners](#listeners)), and, unless a subscriber returns `false`, goes there with
`location.replace`, so the tab's history keeps no entry of it. A page a subscriber keeps sends nothing more: its links
and forms with events are stopped, and the page shows what it chooses. A script of the page's origin could send the
tabs away with messages of its own; it controls the page already, so this needs no defense.

## The client

The application serves the client itself, at `/_bails/client-<hash>.js` (`bails::ajax::client_url()`), where `<hash>`
comes from the file's content, with `Cache-Control: public, max-age=31536000, immutable`. The paths under `/_bails/`
are Bails' own: no page is mounted there. The crates built on Bails serve their scripts and style sheets there too, in
the same way (`bails::asset::Asset`, #61). The client's `<script>` comes right after the meta elements, at the end of
the page's `<head>`. It is not deferred, so the scripts after it, deferred or not, find the client.

A page always loads the client of the server that rendered it, as its URL holds the hash of its content. Only a page
left open across a deploy keeps the client it loaded, and talks to the new server's answers. Where its markup changed
in a way the older client does not read, it falls back to what the browser does without it: a link of a page whose
`data-bails-on-click` has no value (#140), which a client from before reads as no event, is followed as a link, the
`GET` of [Pages without the client](#pages-without-the-client), which sends the same event once and loads the page's
new version. The answers' JSON is the same, so the protocol stays at version 1.

While a request waits or is on its way, `<html>` has the class `bails-busy`. When it takes longer than a moment
(`veilDelay`), the client puts the veil over the page: an element of class `bails-veil` that takes the clicks, and
leaves the focus where it is, so the user types on in a field under it (#1259). On an error it sends the event
`bails:error` to the document, with `{ status }` as its `detail` (`0` for no answer); unless a listener cancels it, the
client shows its message (`errorText`) in an element of class `bails-error` with `role="alert"`, which a click takes
away.

Once the page has loaded (`DOMContentLoaded`), after its deferred scripts and modules, which register their functions,
the client makes the calls of the page's `<meta name="bails-calls">`, in order, as an answer's (#63).

The page's own scripts reach the client as `window.Bails`:

- `Bails.fire(element, event, fields)`: sends `event` as the elements send theirs, through the same queue: to the URL
  of the attribute `data-bails-on-<event>` of `element` or of the closest element around it that has one, with
  `fields` after the tokens. `fields` is an object whose values are text, numbers or booleans, or lists of them sent
  under the same name; `null` and `undefined` send nothing, and `bails-state` and `bails-token` are the client's own.
  A value is sent whole, whatever its length, but `EventContext::param` reads one of at most 4096 bytes (see
  [Request](#request)).
  It returns whether the client took the event: not when no element has the attribute, as when the component is
  disabled, or when the page is going away. An event it took goes as the element's Ajax attributes say (#186): its
  throttle may hold it, and its channel drop it. A widget sends its events so (#23), as a data table its row actions (#62).
- `Bails.leave(element, event, fields)`: sends `event` likewise, but as the page is left (#1219): see
  [Events sent as the page is left](#events-sent-as-the-page-is-left).
- `Bails.register(name, fn)`: the function an answer's `append`, or the page's, name `name`; it gets the call's `args`.
  The client waits for a promise it returns ([Calls that take time](#calls-that-take-time)).
- `Bails.parameters(name, fn)`: the function whose parameters the calls of the elements that name `name` in their
  `dep` send (#186, see [Markup](#markup)), in place of the one registered under the name before: `fn(attrs)` returns
  an object of names and values, each a string or a list of strings. The name is of ASCII letters, digits, `-`, `_`
  and `.`; another, or no function, throws a `TypeError`.
- `Bails.Event`: the topics the client publishes, which the scripts subscribe to (see [Listeners](#listeners)).
- `Bails.ajaxCallListener(name, listener)`: the handlers of the Ajax calls of the elements that name `name` (see
  [Listeners](#listeners)).
- `Bails.onNodeAdded(listener)`: `listener(element)` is called once an update has put `element` into the page: the
  element added, not each of its descendants. It returns a function that stops listening. It is short for a subscriber
  of `/dom/node/added` that leaves out the topic's event.
- `Bails.onNodeRemoving(listener)`: `listener(element)` is called before an update takes `element` out of the page,
  likewise, for `/dom/node/removing`.
- `Bails.onMessage(listener)`: `listener(message)` gets the messages the server pushes (#13), a push's `messages`,
  in order, whether they came by server-sent events or over the socket: it subscribes to `/push/message` and
  `/websocket/message`. It returns a function that stops listening.
- `Bails.nonce`: the nonce of the page's Content Security Policy, or `''` without one (see
  [Content Security Policy](#content-security-policy)). It cannot be changed.
- `Bails.base`: the base path the application is served under, `/shop`, or `''` at the site's root (see
  [Under a base path](#under-a-base-path)), for a script that writes a URL of the application's:
  `` `${Bails.base}/orders.json` ``. It cannot be changed.
- `Bails.configure(options)`: `veilDelay`, the milliseconds before the veil shows (300); `timeout`, the milliseconds
  after which a request with no answer is an error (60 000); `errorText`, the message of an error; `websocket`, whether
  a page of an application that takes WebSockets connects by socket (`true`), or by server-sent events, with its events
  by Ajax (`false`, see "WebSocket").

`onNodeAdded`, `onNodeRemoving` and `onMessage` are what the `Host` of Advanced Widgets' `@antilia/core` needs (#23), so
its components start and stop with their elements.

### Events sent as the page is left

A widget sends what the user did last with `Bails.leave`, in `beforeunload` or `pagehide` (#1219), as an editor its
text. The event goes at once, beside the queue, in a request that outlives the page (`keepalive`), with two fields
more, and nothing hears its answer:

- `bails-leaving`, with the value `1`: the event spends no render, and what it changes is saved over the version the
  page's URL names, as nobody would hear the URL of a new one. The events of one version run one after the other, in the
  order they came, each from what the one before saved (#1704).
- `bails-leaving-id`: a random id of the event, 1 to 64 ASCII letters, digits, `-` and `_` (#1704).

The page asked for again, by a reload or the back button, waits for the events of its version that run, up to the
application's `stale_wait`. It may also reach the server before them, as they go on other connections. So the client
names the events not answered yet in the cookie `bails-leaving`, their ids with a `.` between them, 16 at most, for 10
seconds, with the application's base path as its `Path` and `SameSite=Lax`; the page waits for those the server has not
got, up to a second. An event that goes to another server never comes there, so without sticky sessions such a page may
wait that second. The cookie holds nothing of the user or the session.

### Under a base path

An application may be served under a path of the site rather than at its root, as `https://example.com/shop/` (#199,
`AppBuilder::base_path`), next to other applications or behind a reverse proxy. Every path this document names is then
below it: the pages' URLs (`/shop/orders?e=…`), the client (`/shop/_bails/client-<hash>.js`), the assets, and the
paths of the client's own requests, the [connection](#the-connection) (`/shop/_bails/push`), the
[socket](#websocket) (`/shop/_bails/socket`), its [cookies](#cookies) (`/shop/_bails/cookie`) and the
[downloads](#the-url) (`/shop/_bails/download?t=…`). A language in the path (#184) comes after the base:
`/shop/es/orders`. Bails' own paths never take one.

The page tells the client its base path in `<meta name="bails-base" content="/shop">` (`bails::ajax::BASE_META`),
which the server writes only under a base path, so one client serves every application. The client builds the paths
of the connection, the cookies and the downloads from it. The socket's path is the content of its own meta element,
which the server writes with the base in front. The client takes the meta element only as the server writes it: `/`
and segments of ASCII letters, digits, `-` and `_`, one `/` apart, with no `/` at its end, at most 256 bytes, and not
`/_bails` or below it. A page whose element holds anything else opens no connection, sets no cookies and fetches no
download: the client says so once in the console, rather than send the page's tokens to another application's path.
A download's URL must be below the base path, `/shop/_bails/download?`, or the client does not fetch it.

### Development aids

An application in development mode may ask for two aids (#184), as Wicket's Ajax debug mode and its debug bar:
`AppBuilder::client_log(true)`, the log of the Ajax calls in the browser's console, and `AppBuilder::debug_bar(true)`,
a bar at the bottom of each page with the size of the page's state, the size of the session's data and the page's
version. Both are off by default. Production never writes nor serves them, even when asked: the build logs a warning.

![The debug bar of the counter example, after three Ajax clicks](images/debug-bar.png)

They come from a script of their own, `/_bails/debug-<hash>.js`, built from `client/src/debug.ts` apart from the
client, with a style sheet for the bar, `/_bails/debug-<hash>.css`. Only an application that asks for an aid serves
them, and so only to the machines near it (#272), as any of its requests. The page writes, after the client's
`<script>`:

```html
<meta name="bails-debug" content="log bar" data-state="120" data-session="0" data-version="0">
<link rel="stylesheet" href="/_bails/debug-<hash>.css" nonce="…">
<script src="/_bails/debug-<hash>.js" nonce="…"></script>
```

`content` names the aids, `log`, `bar` or both; with the bar, `data-state`, `data-session` and `data-version` hold
the page's sizes and version, and the style sheet comes. The script listens to the client's topics, as any page's
script can (see [Listeners](#listeners)):

- The log tells each call as it goes, `/ajax/call/beforeSend`: its event, its element's id, or for an element without
  one the path of the component whose event its URL sends (#140), its URL and its fields;
  then its answer, `/ajax/call/success`, with what it does in a few words, or its failure, `/ajax/call/failure`; each
  in a collapsed group. No token is logged whole: the values of the URLs' `s`, `t`, `k`, `mark` and `c` and the link
  keys after an event's `~`, an answer's `state` and `mark`, and the fields named `bails-…` are cut to their first 4
  characters, `7f3a…`. The values of the form's password fields are hidden, a file is told by its name and size, and
  the markup of each update by its length alone, as it holds the page's links, with their tokens and keys.
- The bar shows the sizes of the meta, then those of each answer's [`debug`](#answer). It shows sizes and the version
  only, never an id, a token or what the session holds; its look is the style sheet's alone, so it keeps to the
  default Content Security Policy, and its button hides it.

### Content Security Policy

Bails sends a strict `Content-Security-Policy` on its pages (#183, `bails::headers`): scripts and style sheets of the
application's own origin, or with the page's nonce, a value made for that answer alone. The page writes it on the
client's `<script>`, on its head items and on the plain `<script>` and `<style>` elements of its templates. The answers
to Ajax requests, and the pushes, are not documents: they carry no policy and no nonce, and the page keeps the policy
it loaded with.

- The client reads the nonce from its own `<script>`, `document.currentScript.nonce`, as it starts: once the page has
  loaded, the browser hides the nonce of its elements, which show `nonce=""`.
- It gives the scripts and style sheets an answer's `head` brings the page's nonce, so they load under a policy that
  allows only what carries it.
- An update never changes an element's `nonce`: morphing leaves the attribute as it is.
- `Bails.nonce` gives it to the page's own scripts, for the elements they add whose URLs the application controls, as
  a module of the application loads another. Never for elements made from data read out of the page or the request:
  markup an attacker slipped into the page would then run (a script gadget).

The policy refuses inline event handlers, `style` attributes and `javascript:` URLs, in the page and in the `html` of an
update: an update brings classes from style sheets, and a script that sets `element.style` changes the look.

### Listeners

The listeners of the Ajax calls and their answers (#152) are of three kinds: the application's on the server, which see
and add to every answer that updates a page; the page's scripts', which subscribe to the topics the client publishes,
the moments of every call among them; and an element's, the handlers a script registers under a name that the element
gives its calls. Their names, and the order of the moments, are those of Apache Wicket's API, the model of this design,
so that a Wicket developer knows them (see the table below).

#### The application's

An `AjaxRequestListener`, added with `AppBuilder::ajax_request_listener`, runs for every answer that keeps the page and
updates it, whichever page and component it is for and however the event came: by Ajax, over the socket, or from a
topic a push fired. Its `on_before_respond` sees the event, the page and its state, the feedback messages and what the
handler asked the answer for, and adds components, the focus and calls; a component that a page does not have is left
out of its answers, so one listener serves every page, as one that adds the feedback panel. Its `on_after_respond` sees
the answer as it goes, and adds calls to it. The listeners run in the order they were added; one that panics behaves
as a handler that panics (#156). The Rust documentation of `bails::listener` tells the rest.

Its third method, `update_ajax_attributes`, as Wicket's `updateAjaxAttributes`, runs while a page renders, for each
event of each element that sends one, whatever component writes it, and changes the attributes of its calls (#186):
it sees the event, the component's path and the request, and the attributes the component set, after which it runs,
so the last listener's word stands. The element gets the attributes that are not the client's default in
`data-bails-ajax`, as above. It runs for every element of every page rendered and of every component an Ajax answer
renders, so it is quick, and loads nothing.

#### The page's scripts'

A page loads its scripts as any other, as modules, never inline: one that a component asks for (`Component::head`), or a
`<script type="module" src="…"></script>` in the `<bails:head>` of a layout (#36, see
[Layouts](layouts.md#bailshead)), which then every page that extends the layout has. Modules run once the page is read,
before its calls and its connection, so they hear everything:

```js
// /assets/audit.js, in the layout's <bails:head>
const { Topic } = Bails.Event;
Bails.Event.subscribe(Topic.AJAX_CALL_BEFORE, (event, attrs) => {
    attrs.ep.push({ name: 'tab', value: sessionStorage.getItem('tab') });
});
Bails.Event.subscribe(Topic.AJAX_CALL_FAILURE, (event, attrs, error, status) => {
    console.warn(`${attrs.e} of ${attrs.c} failed`, status, error);
});
```

- `Bails.Event.subscribe(topic, subscriber)` adds `subscriber` to the topic's subscribers, and returns a function that
  takes it away again, and no other subscription of the same function. The topic `*` gets every topic.
- `Bails.Event.unsubscribe(topic, subscriber)` takes `subscriber` away from the topic's; without `subscriber`, every
  subscriber of the topic; without `topic`, every subscriber of every topic, the client's aliases' too.
- `Bails.Event.publish(topic, ...args)` publishes a topic of the scripts' own to its subscribers.
- `Bails.Event.Topic` holds the names of the client's topics.

A subscriber gets an event first, `{ type }`, whose `type` is the topic published, then the topic's arguments. The
subscribers run in the order they subscribed, the topic's before those of `*`. One that throws is logged on the
console, and stops neither the others nor the call.

| `Bails.Event.Topic` | Topic | Arguments after the event | Published when |
|---|---|---|---|
| `AJAX_CALL_INIT` | `/ajax/call/init` | `attrs` | the event happened, and the call joins the queue |
| `AJAX_CALL_QUEUED` | `/ajax/call/queued` | `attrs`, `channel` | the call waits its turn behind another one (#1608); `channel` is the name of its channel, empty without one. A call that goes at once does not get it |
| `AJAX_CALL_DROPPED` | `/ajax/call/dropped` | `attrs`, `reason` | the call will never go (#1608), for one of the [reasons](#dropped-calls) below |
| `AJAX_CALL_BEFORE` | `/ajax/call/before` | `attrs` | the call's turn came |
| `AJAX_CALL_PRECONDITION` | `/ajax/call/precondition` | `attrs` | its element's preconditions passed; `false` from a subscriber cancels the call |
| `AJAX_CALL_BEFORE_SEND` | `/ajax/call/beforeSend` | `attrs` | the call's body is written, and it is about to go |
| `AJAX_CALL_AFTER` | `/ajax/call/after` | `attrs` | the call went, and its answer has not come yet |
| `AJAX_CALL_PROGRESS` | `/ajax/call/progress` | `attrs`, `loaded`, `total` | a call that sends files sent `loaded` bytes of its body's `total`, or of `0` while the browser does not know it (#177); Bails' own, Wicket's client has no such topic |
| `AJAX_CALL_SUCCESS` | `/ajax/call/success` | `attrs`, `answer`, `status` | the answer, the JSON above, was applied; `status` is 200 |
| `AJAX_CALL_FAILURE` | `/ajax/call/failure` | `attrs`, `error`, `status` | the call failed, as above: `status` is the answer's, or `0` for none |
| `AJAX_CALL_COMPLETE` | `/ajax/call/complete` | `attrs`, `status` | after its success or failure |
| `AJAX_CALL_DONE` | `/ajax/call/done` | `attrs` | the call is over, whatever became of it |
| `DOM_NODE_ADDED` | `/dom/node/added` | `element` | an update put `element` into the page, as `onNodeAdded` |
| `DOM_NODE_REMOVING` | `/dom/node/removing` | `element` | an update is about to take `element` out, as `onNodeRemoving` |
| `WEBSOCKET_OPEN` | `/websocket/open` | | the page's socket opened (#14) |
| `WEBSOCKET_MESSAGE` | `/websocket/message` | `message` | a push that came over the socket brought `message` |
| `WEBSOCKET_CLOSED` | `/websocket/closed` | | the socket, which had opened, closed |
| `WEBSOCKET_ERROR` | `/websocket/error` | | the socket failed; it closes then |
| `PUSH_OPEN` | `/push/open` | | the page's connection of server-sent events opened (#13) |
| `PUSH_MESSAGE` | `/push/message` | `message` | a push that came by server-sent events brought `message` |
| `PUSH_CLOSED` | `/push/closed` | | the connection, which had opened, closed |
| `DOWNLOAD_BEFORE` | `/download/before` | `attrs`, `download` | the call's answer ordered a download, its `download`, which the client is about to fetch (#179) |
| `DOWNLOAD_SUCCESS` | `/download/success` | `attrs`, `download` | the file came: saved, or taken by the browser |
| `DOWNLOAD_FAILURE` | `/download/failure` | `attrs`, `download`, `status`, `text` | the download failed, and nothing was saved: `status` is its answer's, or `0` for none |
| `TAB_DUPLICATE` | `/tab/duplicate` | `url` | a second tab shows the page (#180), which sent nothing and is about to go to `url`, or `null` when the server named no URL of its origin; `false` from a subscriber keeps the page, which sends nothing more; Bails' own |

The attributes of a call, `attrs`, are one object from its `init` to its `done`:

- `u`: the URL the call posts to.
- `e`: the event's name: `click`, `submit`, a script's, `push`.
- `c`: the id of the element that sends the event; empty when it has none, as a component's element that needs no id
  (#140).
- `f`: the id of the form a submit sends, or whose fields a call with the attribute `f` sends (#186); absent for
  another event.
- `ep`: the fields the call sends after the page's tokens, read when the event happened, as `{ name, value }` objects:
  a form's, a control's, a script's. A listener adds to them, or changes them, up to the precondition; from
  `beforeSend` on, the body is written. A value is text, a number or a boolean, or a file; `null` and `undefined` send
  nothing, and `bails-state` and `bails-token` are the client's own, so a field of theirs is logged and left out.
- `element`: the element that sends the event.
- `event`: the browser's event that made the call; absent for one a script fires, or a push.
- `socket`: whether the call goes over the page's socket, known from `beforeSend` on.
- `ch`, `tr`, `pd`, `sp`, `rt`, `sel`, `dep`, `sr`, `i`, `nv`, `v`, `cu` and `bu`: the call's attributes (#186), from its element's
  `data-bails-ajax`, absent at their defaults (see [Markup](#markup)). An `init` may change `ch`, which chooses what
  the channel drops after it, and a listener `rt` up to `beforeSend`; the others it reads. The parameters of the
  element's `ep` and of the functions of its `dep` are in `ep` by `init`.

Every call that has its `init` has its `done`, once: the call that went, whether it succeeded or failed; the call
cancelled by a precondition, which is not dropped; and the call [dropped](#dropped-calls), right after its `dropped`. A
second submit of a form whose submit waits is no call, and has neither. Once the client stopped, it publishes nothing more. On a failure, the `bails:error` event above
comes after the `failure` moment and before `complete`.

`AJAX_CALL_PRECONDITION` is a Bails addition: Wicket publishes the topic once the preconditions passed, and its
subscribers cannot cancel. In Bails, a subscriber that returns `false` cancels the call as an element's precondition
does, so that one script guards every call of the pages, as a confirmation before leaving unsaved work. The topics of
the server-sent events, `/push/…`, are Bails' own too: Wicket has the socket's alone. So is `/ajax/call/progress`
(#177): Wicket's `UploadProgressBar` asks the server how much of a form's files came, again and again; Bails' client
knows how much it sent, and tells it to the page as it goes, so a page's script draws a bar of its own. And so are
`/download/…` (#179), the moments of a download, which come between its call's `after` and its `success`.

#### Dropped calls

A call that will never go gets its `dropped`, with the reason (#1608). The first three are Wicket's, the others Bails'
own:

| Reason | The call never goes because |
|---|---|
| `drop` | a newer call of its `drop` channel took its place |
| `active` | another call of its `active` channel waited or was on its way |
| `throttle` | a newer event took its place while its throttle held it |
| `newer` | a newer `input` or `change` of the same control took its place, or a newer push of the same topic |
| `failure` | the call before it failed |
| `gone` | while it waited, its timer stopped, its element or its form left the page, or its element stopped sending the event |
| `leave` | the page goes away |

Its `done` comes right after, where Wicket's client ends a call with one of the two, so a script that undoes in `done`
what it did in `init` needs no `dropped`. A call that its throttle held is the exception: it had no `init`, so it has
its `dropped` alone, whether a newer event replaced it or the page went away. In development the client writes to the
console the calls that wait and those it drops, with the reason.

#### An element's

`ComponentExt::ajax_call_listener(name)` names an Ajax call listener for the calls of the component's element: its
attribute `data-bails-call-listeners` gets `name`, after the names given before. A page's script registers its handlers
under the name:

```rust
let delete = Link::new(|orders: &mut Orders, cx| { /* … */ }).ajax_call_listener("confirm-delete");
```

```js
Bails.ajaxCallListener('confirm-delete', {
    precondition: (attrs) => confirm('Delete the order?'),
    done: (attrs) => attrs.element.focus()
});
```

The handlers are `init`, `queued`, `dropped`, `before`, `precondition`, `beforeSend`, `after`, `progress`, `success`,
`failure`, `complete` and `done`, each optional. Each gets the call's attributes first, then the arguments of its topic:
`queued(attrs, channel)`, `dropped(attrs, reason)`, `progress(attrs, loaded, total)`, Bails' own (#177), for a call that sends files, `success(attrs, answer, status)`, `failure(attrs,
error, status)` and `complete(attrs, status)`. A `precondition` that returns `false` cancels
the call: the handlers after it, and the topic, do not run, and the call is done. At each moment, the handlers of the
element's listeners run in the order the element names them, then the subscribers of the topic. A handler that throws is
logged and stops neither the others nor the call. A name registered again replaces the handlers registered before; a
call whose element names a listener that no script registered logs it, and goes on.

#### Wicket → Bails

| Wicket | Bails |
|---|---|
| `AjaxRequestTarget.IListener` | `AjaxRequestListener` |
| `onBeforeRespond(map, target)` | `on_before_respond(&self, cx)`, with `cx.updates()` and `cx.add(&handle)` |
| `onAfterRespond(map, response)` | `on_after_respond(&self, cx, answer)`, with `answer.append` |
| `updateAjaxAttributes(behavior, attributes)` | `update_ajax_attributes(&self, cx, attributes)`, with `cx.event()` and `cx.path()` |
| `AjaxRequestAttributes`, a behavior's `updateAjaxAttributes(attributes)` | `bails::ajax::AjaxAttributes`, `ComponentExt::ajax_attributes(events, attributes)`, and `RenderContext::set_ajax_attributes` for a component's own events |
| `AjaxChannel(name, Type.QUEUE)`, `DROP`, `ACTIVE`; `attrs.ch` | `Channel::queue(name)`, `Channel::drop(name)`, `Channel::active(name)`; `attrs.ch`, `<name>\|<kind>`. All of a page's channels share its one queue: no two calls go at once (#176) |
| `ThrottlingSettings(id, delay, postponeTimerOnUpdate)`; `attrs.tr` | `Throttle::new(delay).id(id).postponed()`, `AjaxAttributes::throttle(delay)` and `debounce(delay)`; `attrs.tr` |
| `setPreventDefault(true)`; `attrs.pd` | `AjaxAttributes::prevent_default()`; `attrs.pd` |
| `setEventPropagation(BUBBLE)`, `STOP`, `STOP_IMMEDIATE`; `attrs.sp` | `EventPropagation::Bubble`, `Stop`, `StopImmediate`, and `Closest`, Bails' default: the client listens on the document, so the closest element's call alone goes, and the event goes on; `attrs.sp` |
| `setRequestTimeout(duration)`; `attrs.rt` | `AjaxAttributes::timeout(duration)`; `attrs.rt` |
| `setChildSelector(selector)`; `attrs.sel` | `AjaxAttributes::child_selector(selector)`; `attrs.sel`, and the child's id in `EventContext::child()` |
| `getExtraParameters().put(name, value)`; `attrs.ep` | `AjaxAttributes::param(name, value)`, which refuses the client's own names and a value over 4 KiB; `attrs.ep`, written as `[name, value]` pairs, after which the call's own fields come in the client's `attrs.ep`. Read with `EventContext::param::<T>(name)`, typed |
| `getDynamicExtraParameters().add("return {…}")`; `attrs.dep`, script that `eval` runs | `AjaxAttributes::dynamic_params(name)`; `attrs.dep`, the names of functions the page's script registered with `Bails.parameters(name, fn)`: no code in the attribute, so a strict CSP holds. At most 32 values a call, strings of up to 4 KiB, none of the client's names |
| `AjaxIndicatorAppender`, `IAjaxIndicatorAware.getAjaxIndicatorMarkupId()`; `attrs.i` | `AjaxAttributes::indicator(id)`; `attrs.i`: the element of the id, rendered `hidden`, shows while the call waits or is on its way, in place of the veil, and the call's element is `aria-busy` |
| `AbstractAjaxTimerBehavior(duration)`, its `onTimer(target)` | `ComponentExt::on_timer(Timer::every(duration), handler)`: the client sends the element's `timer`, one tick at a time, the next an interval after the last one's answer; none shorter than 100 ms |
| `AjaxSelfUpdatingTimerBehavior(duration)` | `ComponentExt::self_updating(Timer::every(duration))` |
| the timer's `stop(target)` and `restart(target)`, `isStopped()` | `Timer::when(model)`: the element has the timer while it gives `true`, so a handler that changes the state and adds the component stops it, or starts it again; a tick that comes once it stopped runs no handler |
| the timer while the page is hidden | it waits, and the tick it missed goes once the browser shows the page again |
| `OnChangeAjaxBehavior`, its `onUpdate(target)` | `ComponentExt::on_change(handler)`: `on_update` of `input`, which the browser fires for every control once its value changed, with a debounce of 300 ms on a control one types into |
| `AjaxFormValidatingBehavior(event)`, and `addToAllFormComponents(form, event)` | `Form::validating(handler)`: the form's element takes the `input` of all its fields, and sends every field (`f`) once the user stopped typing. The form checks them and takes nothing: no model is written, and the fields keep what was typed. The handler adds what shows the messages; Wicket adds every feedback panel of the page |
| `setSerializeForm`, a call that sends its form; `attrs.f` | `AjaxAttributes::form_fields()`; `attrs.f`, the form's id for the listeners, as a submit's. The form's files stay out: a submit alone sends them |
| `setSerializeRecursively(true)`; `attrs.sr` | `AjaxAttributes::element_fields()`; `attrs.sr`: the fields inside the element, but its files |
| `AjaxFormChoiceComponentUpdatingBehavior` | `on_update` or `on_change` on a `RadioChoice` or a `CheckBoxMultipleChoice`: the client sends every box of the group that is checked |
| `RadioChoice`, `CheckBoxMultipleChoice` | the same names, with a `ChoiceRenderer`, as `DropDownChoice`; each box has its `<label for>` |
| `suspendCall()` in a script of `prependJavaScript` | the registered function returns a promise ([Calls that take time](#calls-that-take-time)) |
| `target.prependJavaScript("…")` | `EventContext::prepend_call(name, args)`, `AjaxAnswerContext::prepend_call`, `Push::prepend_call`: the answer's `prepend`, calls of functions the page's scripts registered, made before the updates; never a string of script |
| `target.appendJavaScript("…")`, `target.getHeaderResponse().render(OnDomReadyHeaderItem…)` | `EventContext::call(name, args)`, `AjaxAnswerContext::call`, `Push::call`: the answer's `append`, made after the updates and the focus |
| `AjaxClientInfoBehavior`, its `onClientInfo(target, clientInfo)` | `ComponentExt::on_client_info(handler)`, with `EventContext::client_info()`: the client sends the event `client-info` once the page shows the element, without the veil |
| `WebClientInfo`, `ClientProperties`, `Session.getClientInfo()` | `bails::client_info::ClientInfo`, typed and bounded, in the session; `EventContext::client_info()`, `PageContext::client_info()`. The user agent is the request's `User-Agent`; Bails adds the languages, the window, the colour scheme, reduced motion and touch |
| `setGatherExtendedBrowserInfo(true)`, `BrowserInfoPage` | none: no page stands between the browser and the first one asked for; a page that needs the client's information asks by Ajax |
| `AbortWithHttpErrorCodeException(400)` from a handler | `EventContext::fail(error)`: the answer is the error's, a `400` for one of kind `BadRequest`, as `param` gives for a parameter that is no `T` |
| `AjaxLink`, `AjaxFallbackLink` | `Link`: its click goes by Ajax, and without the client the browser follows its `href` |
| `AjaxButton`, `AjaxFallbackButton`, `AjaxSubmitLink`, `AjaxFormSubmitBehavior` | a `Button` in a `Form`: the form's submit goes by Ajax, with `Form::on_submit` and `Form::on_error`; without the client the browser posts the form |
| `AjaxFormComponentUpdatingBehavior`, its `onUpdate` and `onError` | `ComponentExt::on_update(event, handler)` and `on_update_error(handler)` |
| `AbstractDefaultAjaxBehavior`, its `getCallbackUrl()` and `respond(target)` | `ComponentExt::on(event, handler)`: the element's `data-bails-on-<event>` holds the URL, and a script sends an event of its own with `Bails.fire(element, event, fields)` |
| `setMultipart(true)`; `attrs.mp` | none needed: a submit whose form has a field that takes files goes as `multipart/form-data`, by itself |
| `attrs.sc`, the component that submitted | the button's name and value among the fields, as the browser sends them, which the form finds its button by |
| `setWicketAjaxResponse(false)`; `attrs.wr` | none: every event's answer is the JSON above, and a `Resource` answers anything else, at a URL of its own |
| `AjaxNewWindowNotifyingBehavior` | none yet: a page opened in a second tab is #180 |
| `AjaxPreventSubmitBehavior` | none: the page's script stops the Enter key in the field, as the behavior's own script does |
| `AjaxEventBehavior("click keyup")` | `.on("click keyup", …)`, with `EventContext::event()`; any event's name will do, as [Markup](#markup) says |
| `setMethod(Method.GET)`; `attrs.m` | none: every event is a `POST`, whose body holds the request token, which never goes into a URL, where logs, the history and the `Referer` would keep it; an event changes the state, which a `GET` must not. A component's resource (#27) answers a `GET` for what only reads |
| `setAsynchronous(false)`; `attrs.async` | none: a synchronous request freezes the page until its answer, and browsers deprecate it. A call that must come before the next one already does: the queue sends one at a time |
| `setDataType(type)`; `attrs.dt` | none: every answer is the JSON above |
| `getAjaxRequestTargetListeners().add(listener)` | `AppBuilder::ajax_request_listener(listener)` |
| `AjaxCallListener`, added to a behavior's attributes | `Bails.ajaxCallListener(name, { … })` in a script, and `ComponentExt::ajax_call_listener(name)` |
| `getQueuedHandler`, `getDroppedHandler` | `queued`, `dropped`; a call dropped has its `done` too (see [Dropped calls](#dropped-calls)) |
| `onInit`, `onBefore`, `onPrecondition`, `onBeforeSend`, `onAfter`, `onSuccess`, `onFailure`, `onComplete`, `onDone` | `init`, `before`, `precondition`, `beforeSend`, `after`, `success`, `failure`, `complete`, `done`; and `progress`, Bails' own |
| `UploadProgressBar` and its `UploadStatusResource` | `UploadProgress`, filled by the client from `/ajax/call/progress`, with no resource |
| `AjaxDownloadBehavior`, its locations and its `onDownloadSuccess` and `onDownloadFailed` | `EventContext::download` in any handler, `DownloadMode` (`Blob`, `Frame`, `NewWindow`, `SameWindow`) and `ComponentExt::on_downloaded` and `on_download_failed` (see [Downloads](#downloads)) |
| `Wicket.Event.subscribe(topic, fn)` | `Bails.Event.subscribe(topic, fn)`, which returns a function that stops it |
| `Wicket.Event.unsubscribe(topic, fn)` | `Bails.Event.unsubscribe(topic, fn)` |
| `Wicket.Event.publish(topic, …)` | `Bails.Event.publish(topic, …)` |
| `Wicket.Event.Topic.AJAX_CALL_INIT` and the other moments, `DOM_NODE_ADDED`, `DOM_NODE_REMOVING` | `Bails.Event.Topic`, the same names and strings |
| `'/websocket/open'`, `'/websocket/message'`, `'/websocket/closed'`, `'/websocket/error'` | the same strings, and `Bails.Event.Topic.WEBSOCKET_OPEN` and the others |
| the attributes `u`, `e`, `c`, `f`, `ep` | the same, and `element`, `event` and `socket` |
| a subscriber's `jqEvent, attrs, jqXHR, data, textStatus` | `event, attrs, answer, status` |

## Push

The server sends a page what changed without the page asking (#13), over server-sent events: what it pushes is the
answer above, applied as the answers to the page's requests are, with messages for the page's scripts and topics to
fire.

### The connection

A page that has elements with `data-bails-push` opens a connection, with `EventSource`:

```
GET /_bails/push?t=<token>&t=<token>[&mark=<mark>][&last=<id>]
Accept: text/event-stream
```

Under a base path, the path is below it: `/shop/_bails/push` (see [Under a base path](#under-a-base-path)).

- `t`: the tokens of the page's elements, each once, in the order of the page. They name the topics the page
  subscribes to, and the page and its mount, which they must all name; the server checks their signatures against the
  session the request brings (its cookie), so a token another browser copied subscribes nothing.
- `mark`: the page's push mark (#139), the content of its `<meta name="bails-push-mark">`, which a page that
  subscribes to topics has: where the server's pushes stood when the page began to render, signed for the page and its
  session. With it, the server sends first what was pushed to the page since: see [catching up](#catching-up). The
  page sends it with every connection.
- `last`: the id of the last push the page got, when it opens the connection again: the server sends first what the
  page missed since, as far as it kept it. A browser that opens it again by itself sends the header `Last-Event-ID`
  instead. It counts only with `mark`, and moves the start on from the mark, never back before it: the id is not
  signed.
- It must come from the page's own site (`Origin`, or `Sec-Fetch-Site`).

The answer is `200` with `Content-Type: text/event-stream`, kept open. It starts with a comment, or, when the
application asks to be told that the page is left, with the event `leave` (see [leaving the page](#leaving-the-page)).
Each push is an event with an `id` and one line
of JSON, a `Push` (below):

```
id: 3f1a9c0d5e7b2468
data: {"v":1,"fire":[{"topic":"people"}]}

```

While nothing is pushed, the server sends a comment now and then, `:` and an empty line, a heartbeat that keeps
proxies from closing the connection. Other answers: `400` without tokens or with more than 64, or with tokens that are
malformed or name more than one page; `403` from another site, with tokens of another session, or with a mark that is
not the page's, of another page or session, the same bytes whatever is wrong with it; `405` for another method; `503` when the
server holds as many connections as it may, or could not tell whether the rule allows the connection, as its session
store failed, so the page tries later.

When the page's own access or the application's access rule refuses the page the tokens name, with any of the sets of
parameters they carry, or that page is no longer mounted (#297), the connection opens, gets one push, without an id, and
ends (#1882): a browser logs a connection answered with an error as an error of the page's. The page loads again, once a
minute at most in a tab, as one [refused with `403`](#catching-up), and else opens the connection again after half a
minute:

```json
{ "v": 1, "reload": true, "end": true, "refused": true }
```

The access rule is asked about the connection as it opens, and again at a fixed interval, the heartbeat's, whatever
was pushed meanwhile (#297). When it refuses a connection that is open, the server sends a last push that reloads the
page and ends the connection, without an id, and drops what waited. While a check is on its way nothing is pushed, so
a page that reads slowly gets nothing that waited for it once its right is gone (#1666):

```json
{ "v": 1, "reload": true, "end": true }
```

When the server cannot tell, it closes the connection without a push, and the page connects again, which asks anew.
The application closes so the connections of a session whose rights changed, on every server at once
(`Pusher::end_session`).

The page connects again when its elements change its tokens, with `last`, and closes the connection when it goes
(`pagehide`), or its client stops; it connects again, with `last`, when the browser shows it again from its cache. When
the connection breaks, or is refused, it connects again, with `last`, after a while that doubles with each failure, from
a second up to half a minute, each time between half the while and all of it, so that pages that lost their server
together do not come back together.

A server keeps a session's connections to a limit: a new one past it ends the oldest with `end`. It ends them all with
`end` when the session ends, at a logout, or when the store no longer keeps a session it kept when the page rendered
(the `k` of the token), which it checks with the access rule.

### Leaving the page

A connection that closes does not say why: its network broke, and it opens again, or the browser went to another page.
Where the application hears its pages' connections (a `ConnectionListener`, #1596) and waits longer than 2 seconds for
one that broke (`push_grace`), the server asks the page to say when it is left (#1881), as the first event of the
server-sent events, or with `"leave":true` in the socket's first frame:

```
event: leave
data: 1

```

In `pagehide`, once it closed that connection, whichever it was, the page sends a request that outlives it (`fetch` with
`keepalive`), with the first of its tokens alone and no body:

```
POST /_bails/push?t=<token>
```

It is checked as the connection is, but that the access rule is not asked, and answered with `204`. The page is told gone
unless it connects again within 2 seconds, as after a reload or from the browser's cache, rather than within the
`push_grace`. A page whose request does not arrive is told gone after the `push_grace`.

### Catching up

A page that loads again (the new version of a page after an event, a reload, the back button, a link to the same
page) is a new page, which opens its connection once it has loaded: what is pushed meanwhile would be lost to it, as
the old page's connection closed when it went (#139). So the server takes, before the page reads its data, where its
pushes stand: the push mark, `<run>.<count>.<id>~<mac>`, the run of the server, the count of pushes it got and the
id of the last of them, with a keyed hash of the page's session and instance and the mark. It writes it into the page
when the page subscribes to topics, or into the answer that shows the page's first subscribed component (`mark`):

```html
<meta name="bails-push-mark" content="5e0c9b1d2a7f4e36.2a.3f1a9c0d5e7b2468~q3NnFQyG0aDsI8wm3Hh2kA">
```

The page's connection brings it in `mark`, and gets first, before what comes, what was pushed to the page after the
mark, or after its `last` push, when that came later: the pushes to its topics, its session and itself, and no others.
The server that rendered the page finds the mark by its count; another, or one that restarted, by the id of its push.
A mark of another page or session is refused, `403`, so a mark copied from another browser catches up nothing.

The server keeps the last pushes whole (256, `push_replay`), and remembers whom the last 4096 were for. When a push
the page wanted is no longer kept, or the server no longer knows what came after the mark, as when the page connects
to a server that restarted, the first push is a reload, without an id:

```json
{ "v": 1, "reload": true }
```

and the page loads again, its data read anew. Pushes to others that the server dropped do not count.

As the mark is taken before the page reads its data, a push the page's data already shows may come again: `fire`
renders the components from the page's state and data, so it shows the same; messages and calls should do no harm
when they come twice, or carry an id the page's script skips.

A connection that fails before it opens may have been refused: the page shown again from the browser's cache after a
login or a logout has tokens of the session that was. An `EventSource` cannot tell, so the page asks: it sends the same
request with `fetch`, the first time the connection fails to open since the page loaded or since it was last open (one
that opened and closed is no failure), and reads its status alone. On `403`,
it loads again, with tokens and a mark of its own; once a minute at most in a tab (the session storage's
`bails-push-refused`), so a page that keeps being refused never loops, but keeps trying.

### What is pushed

A `Push` is the [answer](#answer) without `state`, `url` and `mark`, which a push never sends, with these keys
besides; all but `v` may be missing:

- `messages` (array of any JSON): for the page's scripts, `Bails.onMessage` listeners, in order: the messages of
  Advanced Widgets' data table, for one.
- `fire` (array of `{ "topic", "data" }`): for each, in order, every element whose `data-bails-push` names the topic
  and that has `data-bails-on-push` sends the event `push`, as `Bails.fire(element, 'push', fields)` would, through the
  same queue, with the fields `topic` and, when the push gave it data, `data`, as JSON. Its component's handler changes
  the page's state and adds the components to render again, so each page renders what changed from its own state, in a
  request of its own session. A `push` of an element that waits in the queue, of the same topic, gives way to the newer
  one.
- `end` (boolean): when `true`, the connection ends and the page does not open it again.
- `refused` (boolean): `true` in the push that refuses a [connection](#the-connection) as it opens (#1882).

The page applies a push in order with the answers to its requests, once the request on its way, and those that wait
before the push came, are done: `redirect` or `reload`; then `head`, waiting for its items; then `prepend`,
`updates`, `focus` and `append`; then `messages`; then `fire`. A push shows no veil, nor do the events of the topics it fires, and one that cannot be applied is logged and dropped.
A push of another `v` ends the connection.

A push to a topic goes to every page of every session subscribed to it, the same push to all: its updates and calls are
the same for each, so what depends on the page or the user goes by `fire`, or to the user's own topic.

[`ajax/push.json`](ajax/push.json), a push that notifies the page, tells the data table its rows changed, and fires
the topic `people`:

```json
{
  "v": 1,
  "append": [
    { "name": "widgets.notify", "args": [{ "level": "info", "text": "Ana added Bob." }] }
  ],
  "messages": [
    { "tableId": "bails-people", "typeId": "reload" }
  ],
  "fire": [
    { "topic": "people", "data": { "added": "Bob" } }
  ]
}
```

## WebSocket

An application may take WebSockets (#14, `AppBuilder::websockets`), for pages that talk with the server often and want
their answers soon, such as a chat. Its pages hold `<meta name="bails-socket" content="/_bails/socket">`, under a
base path with the base in front (`/shop/_bails/socket`, see [Under a base path](#under-a-base-path)), and a page
that would open a connection for its pushes opens a socket there instead: over it, it gets the same
[pushes](#push), and sends its events, which the server answers with the same [answers](#answer). Without the meta
element, and wherever the socket cannot open, the page gets its pushes over server-sent events and sends its events by
Ajax, as above.

### The handshake

```
GET /_bails/socket?t=<token>&t=<token>[&mark=<mark>][&last=<id>]
Upgrade: websocket
Connection: Upgrade
Origin: https://shop.example
```

The query is that of the [connection](#the-connection) of server-sent events, and the server checks the request as it
checks that one, before it upgrades anything: the tokens, of one page, signed for the session the request's cookie
brings, `400` or `403` otherwise; `405` for another method; `503` when the server holds as many connections as it may.
It must also bring `Origin`, the page's own site, or one the application allows: `403` without one. A page of another
site may open a socket to this one, and the browser sends this site's cookies with it, so that, unlike server-sent
events, whose answers another site cannot read, a socket it opened would carry the user's pushes to it and send its
events as the user (cross-site WebSocket hijacking); browsers send `Origin` with every handshake. A request that asks
no upgrade gets `426`; an application that does not take sockets, `404`; and one whose server cannot upgrade, `501`
(the core of Bails runs on any server: `bails-axum` upgrades).

Socket and server-sent events share the server's connections: the same limits per session and per server, the same
pushes kept for those that connect again, the same [catching up](#catching-up), the same heartbeats, which a socket
sends as pings, the same checks of the access rule (#297), and the same end, when the session ends. A socket the rule
refuses, as it opens or later, gets the push that reloads the page, and closes.

### Frames

Every frame is a text frame of one JSON object. The server sends first:

```json
{ "v": 1, "events": true }
```

`v`, the protocol's version: a page that does not know it closes the socket and keeps to server-sent events and Ajax.
`events`, whether the page sends its events over the socket; `false` for a session the browser carries in a cookie
(`SealedSessionStore`), which other requests change. `"leave": true`, when the application asks to be told that the page
is [left](#leaving-the-page). Then, as they come:

- A push, `{ "id": "3f1a9c0d5e7b2468", "push": { ... } }`: a [`Push`](#what-is-pushed) and its id, which the page
  sends as `last` when it connects again. The push that ends the connection may have no id; after it, the server
  closes the socket.
- The answer to an event, `{ "re": 7, "answer": { ... } }`: `re`, the number the page gave the event, and the
  [answer](#answer) the server would have given it by Ajax.
- An event that failed, `{ "re": 7, "error": 403, "text": "Forbidden" }`: the status the Ajax request would have had,
  and its text, at most 1 KiB, which names the cause in development; the page takes it as it takes an Ajax error. An
  event whose handler panicked gets `500` (#156), and the socket stays open for the next.
- `{ "events": false }`: the page sends its events by Ajax from now on, as when an answer made the session one the
  browser carries in a cookie.

The page sends its events, one at a time, as it would post them by Ajax:

```json
{ "event": 7, "url": "/people?e=people.action", "body": "bails-state=7f3a.4~hV2k9QpZx3LmN0aB7cYtRw5sEfGj1uKd&bails-token=yED4Hs0n&action=greet&key=42" }
```

`event`, a number of the page's, which the answer brings back; `url`, the URL of the event's attribute; `body`, the
request's body, `application/x-www-form-urlencoded`, with the tokens first. The server answers it as it answers the
`POST` with `Bails-Ajax: 1`: the same checks of the request token and the state, the same handler, the same answer,
with the headers of the handshake and the cookies the socket knows. A submit whose form holds a file goes by Ajax, as
multipart. While the server handles an event, the pushes keep coming; the page applies them in order with the answer,
as it applies those of server-sent events with the answers of Ajax. An element's Ajax attributes (#186) hold over the
socket as they do by Ajax: the throttles, the channels and the child selectors act before the event goes, the same
queue sends it, and its `rt` ends the wait for its answer frame. A push that ends the connection while an event is
handled comes after its answer.

The server closes the socket, with these codes, on a frame that is no event: one that is not JSON or not of this form,
or comes while eight wait, `1008`; one larger than the body limit and 8 KiB for the URL, `1009`; a binary one, `1003`.
An event to a URL that is not one of a page's events is answered with `400`, and one to a path no page is mounted at,
with `404`.

### Cookies

A frame cannot set cookies. When the answer to an event sets some, as a login or a logout does, its frame brings them
sealed, in `cookie`:

```json
{ "re": 7, "answer": { "v": 1, "redirect": "/board?s=91c2.1" }, "cookie": "w7bS…" }
```

Before it applies the answer, the page sends them to the server, which sets them:

```
POST /_bails/cookie
Content-Type: application/x-www-form-urlencoded

c=w7bS…&bails-token=yED4Hs0n
```

Under a base path, the path is below it: `/shop/_bails/cookie`.

The answer is `204` with `Cache-Control: no-store` and the answer's `Set-Cookie` headers as they were, with their
attributes. The cookies are encrypted, so the page's scripts cannot read the session's id, which `HttpOnly` keeps
from them, and good for 30 seconds, for the browser whose session cookies, its id's and its data's, the socket knew
when the event went: another browser's request, or this one's once its cookies changed, sets nothing. Of the id's
cookie only the id counts, not its mark of whether the store keeps the session (#236), which an answer by Ajax may
have changed meanwhile. The request
must come from the page's own site, with the session's request token, as an event; otherwise it is answered `403`, or
`405` for another method, and sets nothing.

### The page

A page connects by socket when the page has the meta element, the browser has `WebSocket`, and its scripts did not say
otherwise (`Bails.configure({ websocket: false })`). Once open, its events go over the socket, but a submit with a
file, and its pushes come over it. When the socket breaks, it opens it again, with `last`, after the waits of
server-sent events, and sends its events by Ajax meanwhile; an event on its way when the socket broke is an error, as
an Ajax request that got no answer. When the socket does not open, refused or blocked on its way, or the first frame is
of another version, the page keeps to server-sent events and Ajax until it is loaded again.

## Pages without the client

A page works without the client, when its script is blocked or JavaScript is off, as Wicket's do (#131): its links
and forms send their events as a browser sends any link and form, and the answer is a `303` to the page's new version
(post/redirect/get), or to the page the handler sent the browser to, which the browser loads whole. A refused input
shows on that version, with its messages, as after an Ajax submit that adds nothing.

A link carries none of a form's fields, so what was typed and not posted is lost when the user follows one. A page's
`<body>` starts with `<noscript id="bails~noscript"><p class="bails-noscript" role="alert">…</p></noscript>`, which says
so in the page's language (#835); `AppBuilder::noscript_notice(false)` leaves it out. An update of a `<body>` that is a
component brings no notice; the notice's id, which the update lacks, makes the morph take it out rather than match
the body's first child with it.

### Forms

A form's `<form>` has `action` set to the URL of its `submit` event and `method="post"`, and its first children are
the page's tokens, hidden: `<input type="hidden" name="bails-state" value="<state token>">` and
`<input type="hidden" name="bails-token" value="<request token>">`, the session's request token masked with the pad of
the answer that wrote the form, the same as its meta element's in a page, its own in an Ajax answer that updates the form
(#210). The browser posts them first, before any file of a
`multipart/form-data` post, which the server takes only after the request token. Only the outermost form writes them,
and only when it is enabled. The request token goes in the body, never in a URL: it is the session's, and URLs end up
in logs, histories and `Referer`.

The client leaves those hidden fields out of what it sends, and sends its own tokens, from the meta elements, as for
every event. On each answer's `state` it sets the forms' hidden `bails-state` to it too, so the page stays the one the
server renders for the version.

A form whose control takes files has `enctype="multipart/form-data"` (#124), so the browser sends the files; the
server reads such a body as it reads the client's.

A form inside another (#142) is a `<div>` without `action`, `method`, `enctype` or tokens, which the outer `<form>`
has, a file of the inner form making it multipart. Its buttons have `formaction` set to its `submit` URL, so the
browser posts the whole outer `<form>` to it, and the server processes the inner form, without the form around it. A
submit of the outer form processes the forms inside it too, unless one is independent (#163): the whole `<form>`'s
fields are what the browser posts either way. Enter in a field is the browser's: it submits the outer `<form>` with its
first button, so the form that button belongs to processes it, or the outer form when the `<form>` has no button. A
default button of the outer form (#947) is that first button.

### Links

A `Link` on an `<a>` has two URLs. The event's URL, which the client posts to, and `href`, the URL the browser follows
without the client, a `GET` of the page's URL with the version and the event with a key. The `href` holds the event's
URL, so the page writes it there alone, and `data-bails-on-click` has no value (#140, see [Markup](#markup)):

```
/counter?s=7f3a.4~hV2k9QpZx3LmN0aB7cYtRw5sEfGj1uKd&e=increment.click~8A3K_gECXq3v9mJb2Lk
```

- `s`: the version the event goes to, as in the page's own URL, with the id of the page's render (see
  [Each render's events count once](#each-renders-events-count-once)).
- `e`: the component's path and the event, then `~` and the link's key, 19 characters of base64url: the nonce of the
  answer that wrote the link, 6 random bytes, then 8 bytes of an HMAC, made with the application's secret, of the
  session's key (a keyed hash of the session id, never the id), the page instance, the nonce and `<path>.<event>`,
  each with its length. It stands for the request token, which a `GET` cannot carry in a body and which never goes
  into a URL: it lets that one event of that one page go, in that session alone. In another session, for another page
  or another event it is refused, `403`, as is a key of another length, a changed nonce, or a key without one, as the
  pages before #210 wrote. Each answer, a page or an Ajax answer, draws a nonce of its own for the links it writes
  (#210), so two answers never write the same key for a link (see [Compression](#compression)); a key with any nonce
  is good for its link.

The server runs such a `GET` as the event's `POST`, and answers it the same way, with `Cache-Control: no-store`, so the
history holds the version the browser lands on, not the link's URL, and the back button never sends it again. It
refuses it (`403`) when it comes from another site: an `Origin` that is not the page's, or `Sec-Fetch-Site` that is
`cross-site` or `same-site`; `same-origin` and `none` (the address bar, a bookmark) pass, and so does a request
without the header, as from an older browser, because the key guards it. It refuses a prefetch or a prerender
(`Sec-Purpose`, or the older `Purpose`, `X-Purpose` and `X-Moz`, naming one), so a browser that guesses the next
page sends no event. A `HEAD` sends none either (`405`). A `GET` of an event URL without a key is `405`, as before.

The key does not name the version, which `s` does: on each answer's `state` the client sets the `s` of every link
with a key (`<a href>` with `data-bails-on-click` and an `e` holding `~`) to it, so a link opened in a new tab, or
copied, goes to the version the page shows. A link followed twice runs its event once: the second time, the browser
goes where the first went, as after two posts of that render. The back button loads its version's page anew, whose
links carry a render of their own: followed, each makes a version from it.

A version's token longer than 64 characters, as the `SealedStore`'s, which is the state, is not repeated in each link
(#999): the links' `href` has no `s`.

- The client adds it, as the last parameter, to the link with a key that gets a `pointerdown`, a `focusin` or a
  `click`, so one opened in a new tab, or copied, goes to the version the page shows.
- The page's head holds `<noscript><meta http-equiv="refresh" content="0;url=<page>?s=<token>&amp;bails-links=1">`, when
  it has such links: without JavaScript the browser goes at once to the same version with `bails-links`, whose links
  hold the token. The `303` to an event sent without the client goes to a URL with `bails-links` too.
- When JavaScript runs but the client did not load, a link is followed without `s`: the server runs no event, and
  answers with a `303` to the page with `bails-links`, at the version the `Referer` names in its `s`, or started again
  when it names none. The links there work.
- The URL of a lazy panel's content, `data-bails-lazy`, has no `s` either (#1014): the client adds it as it loads it.
Pages and answers carry the tokens and keys, so they are all `Cache-Control: no-store`.

A key never reaches another site in a `Referer` (#188). The address bar never shows a link's URL, since the answer to
it moves the browser to the version's URL, which holds no key. And every answer's `Referrer-Policy`,
`strict-origin-when-cross-origin` by default, gives other sites only the origin, never the path or the query.

Only an `<a>` works so: a `Link` on another element has no URL to follow.

### What needs the client

These send events only through the client, and do nothing without it:

- Ajax behaviors (`ComponentExt::on`) on events other than a link's click and a form's submit: `change`, `input`,
  `dblclick`, keys, focus and any other; and a field's change (`ComponentExt::on_update`).
- Events a script fires with `Bails.fire`, such as a data table's row actions (#62), and the widgets that draw
  themselves in the browser (`data-bails-widget`, #23).
- Pushes (#13) and the WebSocket (#14): their connections, the `push` events they fire, and the events the client
  sends over the socket.
- Calls (`append`, `bails-calls`), focus and the veil.
- Timers (#186): without the client no tick goes, and the page shows what it rendered until it is loaded again.
- A validating form and `on_change` (#186): without the client nothing is checked or taken as the user types; the form
  checks the input when it is submitted. A group of choices (#211) is sent with its form, as the browser sends it.
- What the browser tells of itself (#186): without the client nothing is sent, and the session keeps nothing; a page
  reads `None`. The calls of `prepend`, as those of `append`, are made by the client alone.
- The Ajax attributes (#186), `data-bails-ajax`: without the client nothing holds, drops, delays nor times out an event,
  the browser's default actions are its own, an element's child selector takes nothing, no parameter of `ep` or `dep`
  goes, so `EventContext::param` gives `None` and a handler does without, and no indicator shows: the browser shows
  it loads a page as it does. A link's click or a
  form's submit goes as the browser sends it, once, whatever its channel or throttle says; the page's own `<a>` inside
  an element with a child selector is followed as any link.

A page meant to work without the client offers each of those actions as a link or a form as well, as the server-side
data table does (#32). A link or a form whose handler orders a download works without it: the answer is the file
(see [Downloads](#downloads)).

## Component resources

A component answers for itself at URLs of its own (#27), such as a data table's rows as JSON or an export: the page
writes them, the client or the page's own scripts fetch them. They are not events: the answer is the resource itself,
not an Ajax answer, and the page in the browser stays as it is.

- The URL is the page's, with the version's token in `s`, without its render's id, and the resource in `r`:
  `/orders?s=<state token>&r=<path>.<name>`, where `<path>` is the component's path, as in `list:3:rows`, and `<name>`
  the resource's. The page writes it with the token of the version it renders; an Ajax answer that updates the
  component writes the new version's.
- `GET` (and `HEAD`) reads the version the token names, with its data loaded again for a `DataPage`. What the
  component changes in the state is dropped. The answer is what the component returns: any content type, a download,
  `304` to a conditional `GET`.
- `POST` may change the state, as an upload does. It must come from the page's own site (`Origin`, or `Sec-Fetch-Site`)
  and bring the request token, in the header `Bails-Token` or in the field `bails-token` of a form's body; a form's
  `bails-state` field, when there is one, names the version instead of `s`. The state as the component leaves it is
  saved as a version of its own, after every one of the page's, and the answer brings its token, with a new render's
  id, in the header `Bails-State`. The script that sent
  the request puts it in the `bails-state` meta element, where the client reads the token of each event it sends, so the
  next event reads that version.
- The request must bring the session the page belongs to. Without one the answer is `403`, and no session is begun;
  the state of another session is not found (`410` with the in-memory store). A hidden or disabled component, or one
  inside a hidden or disabled one, answers `403`; a path or name that names nothing, `404`; another method, `405`.
  Errors are written as the page's when the request accepts HTML, and as plain text otherwise.
- The body of a `POST` that brings the request token in `Bails-Token` and the version in `s` is read only once
  everything above was checked, the page's access and the application's rule among it (#160), and the component was
  found visible and enabled (#178): then the component says how it takes it, whole, within the application's body
  limit or its own, or streamed as it comes, such as a large upload (`Component::resource_body`). A body past its
  limit is answered with `413`, before it is read when its `Content-Length` says so; one that stops coming, with `408`;
  a streamed one with a `Content-Encoding`, with `415`, unless the component takes it. A `POST` that brings either token
  in a form's body is read first, within the application's body limit, and checked then; a component that streams its
  body refuses it with `400`. The body of a `GET` is never read.

## Downloads

An event's handler can have the browser download a file without leaving the page (#179), as a button of a table that
exports its rows, or a wizard's last step: `EventContext::download` names the resource that answers it, a component's
(#27) or a mounted one (#26), with its parameters, and how the client fetches it. The page hears how it went: the
client publishes [topics](#the-pages-scripts), and sends events to the component whose handler ordered it, which
update the page as any event, such as a veil gone, a notification or a button enabled again. The answer orders it:

```json
{
  "v": 1,
  "state": "7f3a.5",
  "url": "/orders?s=7f3a.5",
  "download": {
    "url": "/_bails/download?t=<ticket>&k=3f1a9c0d5e7b2468",
    "mode": "frame",
    "id": "bails-export",
    "key": "3f1a9c0d5e7b2468"
  }
}
```

- `url`: the download's one-time URL (see [The URL](#the-url)).
- `mode`: how the client fetches it, `blob` when absent: `blob`, `frame`, `new-window` or `same-window`
  (see [The client's modes](#the-clients-modes)).
- `id`: the markup id of the element of the component that ordered it, which sends the events `downloaded` and
  `download-failed`; absent when the server knows of none.
- `key`: 16 hexadecimal digits, random for each download, that name the cookie which tells how a download of the modes
  `frame`, `new-window` and `same-window` went, `bails-download-<key>`; absent for `blob`. The URL of such a download
  holds it too, in `k`.

A push orders no download: the client takes none from one.

### The URL

`/_bails/download?t=<ticket>` (`bails::ajax::DOWNLOAD_PATH`), below the base path under one (`/shop/_bails/download?…`,
see [Under a base path](#under-a-base-path)), and `&k=<key>` for the modes `frame`, `new-window` and
`same-window`, so the server can answer with the cookie of the outcome even when it cannot open the ticket, as when
the session ended meanwhile. The ticket is sealed with ChaCha20-Poly1305, under a key
made from the application's secret for this purpose alone, with the purpose and the session's key (a keyed hash of the
session id, never the id), framed with its length, as its associated data: so it is worth nothing to another session,
and cannot be read or changed. It holds when it expires, 60 seconds after the answer; 16 random bytes, its id; the page
instance; the mode and the key; and the resource's own URL with its parameters: the page's URL with the new version's token in `s`
and the component's resource in `r`, as in [Component resources](#component-resources), or the URL of a mounted
resource. Its parameters are in the sealed ticket, so they stay out of logs.

The server takes only `GET`: `HEAD` and the other methods are `405`, and spend nothing. It refuses, with `403` and
without spending it, a request from another site (`Origin`, or `Sec-Fetch-Site`, as for a link's key), a browser's
prefetch or prerender, and a request without the session the ticket was made for, or with a ticket that is changed or
another session's, or whose key is not the URL's `k`. A ticket that expired is `410`, and so is one that was spent.

The first request that passes those checks spends the ticket, whatever its answer: its id is kept in the session's
record until the ticket expires, and a second request with it is `410`. The session's store keeps it, so the mark holds
on every server that shares the store, and with a session the browser carries in a cookie (`SealedSessionStore`), the
answer brings the cookie with it; a browser that sent the cookie it had before, without the mark, could fetch the URL
again until it expires, and only that browser. Two requests of the session that write its record at the same moment keep the last
one's, which may lose the mark: then the same session, and only it, could fetch the URL again until it expires. The
mark may move onto the atomic spending of the stores that #176 brings
([#176](https://github.com/reiern70/bails/issues/176)).

Then the server answers the request as it answers the resource's own URL, through the same checks: a component's
resource is read by `GET` from the version the ticket names, which must be of the page instance it names (`403`
otherwise), from a component that is visible and enabled; a mounted resource is answered as at its path. An answer that
is not a success never carries `Content-Disposition`, so the browser saves no failure as the file, and no answer is
kept in a cache (`Cache-Control: no-store`), as the URL serves once:

- For `blob`, an error is answered with its status and plain text, at most 1 KiB, without control characters: in
  production the generic text of its status, as the error pages, and in development the error's own message.
- For `frame`, `new-window` and `same-window`, which the URL's `k` tells, refusals among them, the answer sets the
  cookie `bails-download-<key>`, `<key>` being `k`: `200` with the file, and for a failure `<status>:<text>`, the same
  text as for `blob`, percent-encoded, with `204 No Content` in place of the error, so the frame, the window or the
  page stays as it is, and the address bar never shows the URL. A request from another site, a prefetch, and another
  method than `GET` hear no more than their status, and set no cookie, so no other site fills the browser's cookies
  with them. The cookie is `Path=/; Max-Age=60; SameSite=Strict`, and `Secure` when the request came over HTTPS, as
  the application judges it for `Strict-Transport-Security` (#188): the URL's scheme, or `Forwarded` and
  `X-Forwarded-Proto`; with `AppBuilder::https`, those of the proxies it trusts only, or the server's mark of TLS
  (#184). It is not `HttpOnly`, since the page reads it; it holds no secret.

### The client's modes

The call whose answer orders a download is not over until the download is: the requests after it wait, and the veil
stays while the page is busy, as for any call. The client publishes `/download/before`, fetches the file, publishes
`/download/success` or `/download/failure`, then the call's `success`, `complete` and `done`, then sends the event of
the outcome from the element of `id` when it has its attribute: `downloaded`, or `download-failed` with `status` and
`text`. A failure whose element has no `data-bails-on-download-failed` sends `bails:error` to the document, with
`{ status, download: true }` as its `detail`, whose default shows the client's message.

- `blob`, the default: a `fetch` of the URL, with the session's cookies. A success (`2xx`) is read whole into memory
  and saved, with a link's `download`, under the name of its `Content-Disposition` (its `filename*` first, then its
  `filename`), or `download`. Any other status is a failure, with the answer's text. The client knows how it went, and
  saves only a success. The fetch follows no redirect: one is a failure. The veil lifts once the file is saved, and
  the blob's object URL goes right after.
- `frame`: a hidden `<iframe>` whose `src` is set before it joins the page, so it adds nothing to the history. The
  browser saves the file as it comes, never whole in memory: for large files.
- `new-window`: a new window opens at the URL, as for a file the browser shows, such as a PDF. It opens blank, the
  client takes away its `opener`, so it cannot reach the page, then sends it to the URL. On a failure the client
  closes it. A window the browser refuses to open, as a pop-up blocker does, is a failure with status `0`.
- `same-window`: the page's own window goes to the URL. A file the browser saves leaves the page where it is.

For the last three, the client looks for the cookie `bails-download-<key>` every 100 ms, takes it away once read, and
gives up after its `timeout`, as a failure with status `0`, and after 65 seconds whatever the timeout, even none: the
ticket's life and a little more, since a download the browser blocked, or a frame that failed before any answer, sets no
cookie. The cookie comes with the answer's headers, so the veil lifts when the browser takes the file, not when its last
byte came. A file that the resource answers to be shown, not saved (no `Content-Disposition: attachment`), shows in the
new window, or in place of the page, at the download's URL, spent by then.

### Without the client

A link or a form whose handler orders a download, followed without the client, is answered with the resource's answer
itself, once the event's version of the state is stored, with `Content-Disposition: attachment` however the resource
answered: the browser saves the file and stays on the page, and never shows the link's URL. The page shown is the one
before the event, and its component hears nothing of how the download went: `downloaded` and `download-failed` need
the client. A failure is answered as the event's would be: the error page.

### Over the socket

An event sent over the socket (#14) is answered there with the same `download`; the file comes over HTTP, as the client
fetches it, with the session's cookies. The ticket needs no cookie set when it is made, so it works whichever way the
event went.

### Where the URL goes

The URL never reaches another site, nor the history: `blob` fetches it, `frame` loads it in a frame that adds nothing to
the history, and a failure in the other modes leaves the window where it was. Every answer's `Referrer-Policy`,
`strict-origin-when-cross-origin` by default (#188), gives another site only the origin of a page that links to it,
never the path or the query. A file shown in a window, as above, shows the spent URL, which is worth nothing to anyone.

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
  "append": [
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
  "append": [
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

[`ajax/download.json`](ajax/download.json), the answer to a click of a table's export button, which shows that it
exports and has the browser download the file in a hidden frame; its element sends `downloaded` or `download-failed`
when it went:

```json
{
  "v": 1,
  "state": "7f3a.5",
  "url": "/orders?s=7f3a.5",
  "updates": [
    { "id": "bails-export", "html": "<button id=\"bails-export\" data-bails-on-click=\"/orders?e=export.click\" data-bails-on-downloaded=\"/orders?e=export.downloaded\" data-bails-on-download-failed=\"/orders?e=export.download-failed\">Exporting…</button>" }
  ],
  "download": {
    "url": "/_bails/download?t=BWwAvwyZA44nyNrD8zhjZ8eKAlfaRbMvnq7FRO6Gc5ab-umMUMHG6jnhJ_KPQoIl-5gzxDn2h60StFwTbyjQ8TmPN3QjBv46COoCLwwD-qw78hSlYwE7SzUiAIxduSJi&k=3f1a9c0d5e7b2468",
    "mode": "frame",
    "id": "bails-export",
    "key": "3f1a9c0d5e7b2468"
  }
}
```

[`ajax/redirect.json`](ajax/redirect.json) and [`ajax/reload.json`](ajax/reload.json):

```json
{ "v": 1, "redirect": "/customers/42" }
```

```json
{ "v": 1, "reload": true }
```
