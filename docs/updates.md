# How an Ajax answer updates the page

An event's answer lists the components it updates, each as the new outer HTML of its element, by its markup id
([the protocol](ajax-protocol.md#answer)). Wicket's client replaces each such element whole. Bails' client morphs it
(#840): the element of the page becomes the update's HTML, but the nodes that stay are kept, with what the user and the
page's scripts did to them. This document says how, what an update keeps and what it does not, what an application
does to be safe, and how it compares with Wicket. It begins with [how a handler names the
components](#which-component-a-handler-names).

The server sends the same HTML either way: the component's whole element, rendered as for the page. Morphing is the
client's work alone, and it changes nothing of what goes over the wire.

## Which component a handler names

A handler changes the state, and names the components that show the change. The name is a `Handle`: declare it, give it
to the component, and add it.

```rust
const TOTAL: Handle = Handle::new();

// Where the page is built.
total: Label::new(|order: &Order| order.total()).handle(TOTAL),
more: Link::new(|order: &mut Order, cx| {
    order.boxes += 1;
    cx.add(&TOTAL);
}),
```

The component is found wherever the page has it, so it may move or get another `bails:id`. A name that is not declared
does not compile, and neither does `cx.add("total")`. A handle that no component carries, where `.handle(TOTAL)` was
forgotten, fails the event.

| To render | Call |
|---|---|
| A component the page builds | `cx.add(&TOTAL)` |
| One inside it, such as a row of a list, or a part of a ready-made widget | `cx.add_inside(&ORDERS, "rows:12")` |
| The component whose event runs, one inside it, or one beside it | `cx.add_self()`, `cx.add_child("confirm")`, `cx.add_beside("error")` |
| The whole page | `cx.add_page()` |
| One of which there is only a path | `cx.add_path(path)`: see [below](#when-a-path-is-right) |

`focus`, `remove`, `insert`, `call_on` and `visit_children` take a handle too, and each has a twin that takes a path,
such as `focus_path`.

Several components may carry one handle, as the rows of a list do, or a panel used twice. Those nearest to the component
whose event runs are meant: those whose paths have the longest start in common with its own. So the link of a row finds
its own row. When several are equally near, `add` renders each of them, and `focus` and `insert`, which need one, fail
the event.

### When a path is right

A component's path is its `bails:id`s from the page's root, joined by `:`, as `form:name`. The compiler does not check
it: once a component is renamed or moved, a path written in the code is wrong, and the event fails. Use a handle
wherever the code can give the component one. `add_path` and its like are for the rest:

- **The parts of a widget**, which its own handlers name. Every copy of the widget would carry the same handles. Where
  one copy is inside another, a part of the outer one and the same part of the inner one can be equally near to the
  component whose event runs, and both would be updated. A path made from the running component's own names one part of
  one copy. Where the part is that component, or is inside or beside it, `add_self`, `add_child` and `add_beside` say so
  without a path; from deeper in the widget, `cx.around("form")` gives the path of the component that has the child
  `form`, for `add_path` and `add_path_inside`.
- **A path that is data**: one that a caller gives, or that the state keeps.
- **The whole page**, for a visitor: `cx.visit_children_path("", …)`.

[Reusing components](reusing-components.md#a-part-a-handler-renders-again) has an example of a widget's part.

## The order of an answer

The client applies an answer in this order ([the protocol](ajax-protocol.md#answer) has each field):

1. `redirect` or `reload`: the browser leaves or reloads the page, and nothing else is applied.
2. `state` and `url`: the page's state and address.
3. `head`: the scripts and style sheets the answer's components bring, which the client waits for.
4. `prepend`: the calls made before the updates, while the elements they change are still as they were (#186). The
   updates wait for a promise one returns, as that of an animation (#1604).
5. `updates`: each element, in order, is morphed into its new HTML.
6. `focus`: the element the handler asked to focus, `cx.focus(&NAME)`.
7. `append`: the calls made after the updates, `cx.call("name", args)`.
8. `download`: a file the handler has the browser download (#179).

An update whose id the page lacks is skipped, unless it says where its element goes (`place`, #409): then the element is
put there whole.

## How an element is morphed

The client parses the update's HTML with the page's own parser, in a `<template>`, so that a `<script>` in it is
inert, and takes the element with the update's id. Then it walks the two trees together:

- An element whose tag stays the same keeps its node: its attributes become the update's, one by one, and its children
  are morphed in turn. An element whose tag changes is replaced, as is a node that changes kind (an element for a
  text, say).
- A text node keeps its node, and takes the update's text.
- Among the children of an element, a new child with an id takes the old child with that id, wherever it was among
  its siblings, and is moved to its new place when it moved. A new child without an id takes the old child at its
  place when that has the same tag and no id; the client does not look further. An old child that no new child takes
  is removed; a new child that takes none is added.
- A form control whose `name` the update changes takes the update's value, never the one the user gave it, so what
  the user typed is not sent under another field's name. In development mode, the client warns once per update when
  it matched such a control by its place: the rows around it need ids (#857).
- An element with `data-bails-widget="<version>"` (#23), whose content a component draws in the browser, is never
  morphed: it is left alone, attributes and content, while its version stays the same, and replaced whole when the
  version changes.
- A `<template>` takes the update's content whole.

Ids are matched among siblings only: an element that moves to another parent is removed there and added again here.
The page's scripts hear of each element the client adds and of each it removes, through `Bails.onNodeAdded(fn)` and
`Bails.onNodeRemoving(fn)`, the topics `/dom/node/added` and `/dom/node/removing`, which are Wicket's names. The
widgets of Antilia Widgets start and stop on them.

## What an element that stays keeps

- **Its identity.** The node is the same, so a script's references to it, the listeners it added with
  `addEventListener`, and the properties it set on it survive.
- **The focus.** The focused element stays focused. One that moved is focused again once the updates are applied, as is
  the element with its id when the update replaced it.
- **The caret and the selection** of a text field or a text area, with the focus.
- **What the user typed.** A text field or a text area that has the focus keeps its value, but against the answer of the
  request that sent it while the user changed nothing since, such as the form they sent with Enter (#859); so does any
  control the user changed after the request went, which the answer cannot know of: a text field, a check box, a select,
  a radio button, whose whole group keeps the user's choice (#858). Every other control takes the value the update
  writes, the server's. A password keeps its value until the answer of a submit, since the server never writes one back
  (#495). A file input is never touched: a script cannot set what it holds.
- **What is typed into a `contenteditable`** element while it has the focus: its children are left alone, and only
  its attributes change.
- **Its scroll position**, and that of its children that stay in place.
- **The page an `<iframe>` shows**, while it stays in place: it does not load again.
- **Its `nonce`** (#183), which the browser hides from scripts and an update does not carry, and the `tabindex="-1"`
  that lets a script's focus stay on an element (#572).

## What an update resets, on purpose

The server's markup is the truth of what a component shows. What a page's script changed in an element the server
writes is undone by the next update of that element:

- the classes, attributes and inline styles a script added or removed;
- the children a script added, and the text it changed;
- the value of a control the user changed before the request went, and left since. The update writes what the server
  has: when the request carried the control, that is what the user gave it, or what the server made of it; when it did
  not, as for a field of a form that another element's event updates, what the user typed there is lost, as in Wicket.

Markup a script manages goes into a widget (`data-bails-widget`), which updates leave alone, or into an element the
server does not write; or the script does its work again when `Bails.onNodeAdded` tells it the element came back.

## What an update runs: nothing

An update never runs script. A `<script>` in it is parsed by a `<template>` and stays inert, and an inline handler,
`onclick="…"`, is refused by the page's Content Security Policy, which allows no inline script (#183). What a page
does after an update, it does in its own script: a function it registered with `Bails.register("name", fn)`, which the
handler calls with `cx.call("name", args)`, or a subscriber of `Bails.onNodeAdded`.

Wicket does the opposite: its client recreates each `<script>` of the new markup so that it runs, as jQuery did, and a
component's `renderHead` adds script to run after the update. That is what Bails gives up for a strict policy.

## What an application does to be safe

- Give each row of a list that changes an id that follows the row, not its index, so that morphing follows the row
  wherever it goes: a markup id does, whose path holds the row's key. The rows of a `ListView` and of a
  `RepeatingView` write theirs (#857).
- Update the smallest component that changed, not the page's whole body: the less morphed, the less reset.
- Put markup a script draws or changes into a widget, or start the script again on `Bails.onNodeAdded`.
- Move the focus with `cx.focus(&NAME)`, not with a script that runs after the answer.
- Send the fields an update writes again: an event that updates a form sends its fields (a submit, or
  `AjaxAttributes::form_fields()`), so what the user typed reaches the server before the server writes it back.
- Have markup a script or a library changes, or whose structure changes whole on each update, replaced whole with
  `.replaced_on_update(true)`, or every update with `AppBuilder::replace_updates(true)` (#852).

## Compared with Wicket

Wicket's client applies each `<component>` of its answer with `Wicket.DOM.replace`: it parses the new markup in a
`<template>`, recreates its scripts so that they run, and replaces the element with `replaceWith`, publishing
`/dom/node/removing` with the old element and `/dom/node/added` with the new one. `Wicket.Focus` remembers the id of
the last focused element, from `focusin`, sends it in the `Wicket-FocusedElementId` header, and, when the answer
replaced that element, focuses the element with the same id again. `target.focusComponent(c)` focuses another one.

| | Wicket | Bails |
|---|---|---|
| An updated element | replaced whole | morphed: the nodes that stay are kept |
| The HTML sent | the component's whole element | the same |
| The focus | given back, by the id of the last focused element | kept; given back to a moved or replaced element, by its id |
| The caret and the selection | lost: the field is a new one | kept |
| What the user typed into a field the answer updates | lost, unless the server's model holds it | kept while it has the focus, but against the answer of the request that sent it, or when the user changed it after the request went |
| A field the user did not touch | the server's value | the server's value |
| Listeners a script added, its references and properties | lost: the element is a new one, so the script binds again on `/dom/node/added` | kept |
| Classes, attributes and children a script added | lost | lost |
| The scroll position inside the element | lost | kept |
| An `<iframe>` inside the element | loads again | kept, while it stays in place |
| CSS transitions | start from nothing | go on, from the old values to the new |
| Scripts in the new markup | run | never run; the handler calls a function the page's script registered |
| Inline handlers in the new markup | run | refused by the Content Security Policy |
| Elements a script draws | `/dom/node/added` starts the script again | widgets: left alone, or replaced whole when their version changes |
| `/dom/node/removing`, `/dom/node/added` | for each replaced element | for each element removed and added, and for each widget replaced |
| Focus another element | `target.focusComponent(c)` | `cx.focus(&NAME)` |

Morphing is what libraries such as idiomorph and morphdom do for htmx, Turbo and Phoenix LiveView, for the same
reason: a server that renders HTML can update a page without the page forgetting what the user was doing in it.

## Tests

- `client/test/morph.test.ts`: the unit tests of the morph, in a DOM of its own.
- `crates/bails-browser-tests/tests/client/morphing.rs`: the browser tests of what this document says, in Chrome,
  against a page whose every answer the test writes, under a strict Content Security Policy.
- `crates/bails-browser-tests/tests/client/morph.rs`: a text field of the board page that keeps its caret and what was
  typed while its answer comes.
