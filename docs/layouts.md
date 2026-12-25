# Layouts: inheritance and composition

Most pages of an application share a frame: the `<head>` with its style sheets, a header with the user's name, a menu,
a footer. Bails has two ways to write it once, and both are checked at compile time.

- **Inheritance** (#36), as Wicket's `<wicket:extend>` and `<wicket:child>`: the page's template extends a layout, and
  the macro merges the two files before anything runs. The page's components and the layout's sit at the page's level.
- **Composition**: the layout is a template with a slot, and each page's content is a panel in the slot.

## Inheritance

The layout is a template with `<bails:child/>` where the pages' content goes, and ids of its own:

```html
<!-- src/layout.html -->
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<bails:head>
<title><bails:message key="title">Shop</bails:message></title>
<link rel="stylesheet" href="/shop.css">
</bails:head>
</head>
<body>
<header>Signed in as <span bails:id="user">Ana</span></header>
<main><bails:child/></main>
</body>
</html>
```

A page's template wraps its content in `<bails:extend>`, which names the layout's file, next to the page's. What is
outside it is left out, so the file can still be opened in a browser with some context around it:

```html
<!-- src/orders.html -->
<html><body>
<bails:extend layout="layout.html">
<h1 bails:id="heading">Orders</h1>
<ul><li bails:id="rows"><span bails:id="number">A-1001</span></li></ul>
</bails:extend>
</body></html>
```

`#[template]` writes a struct for each file. The page's has its own ids and a field `layout`, which holds the layout's
struct, so one function builds the layout's components for every page that extends it:

```rust,ignore
#[template("layout.html")]
pub struct Layout;

#[template("orders.html")]
pub struct OrdersView;

/// The layout's components, the same for every page of the shop.
fn layout() -> Layout<impl Component<Shop>> {
    Layout {
        user: Label::new(|shop: &Shop| shop.user.clone()),
    }
}

impl Page for OrdersPage {
    // …
    fn build(_shop: &Shop) -> Box<dyn Component<Shop>> {
        Box::new(OrdersView {
            layout: layout(),
            heading: Label::new(|shop: &Shop| format!("{} orders", shop.orders.len())),
            rows: ListView::new(/* … */),
        })
    }
}
```

The layout's `user` and the page's `heading` are both at the page's level: their paths are `user` and `heading`, as in
Wicket. A value of another struct in `layout` does not compile: the field takes only the struct of the layout the
template names.

- A layout can extend another layout: the page's `layout` holds the middle layout's struct, whose own `layout` holds
  the outer one's.
- A layout whose files have no ids gives no field `layout`.
- A layout renders on its own too, with nothing where `<bails:child/>` is.
- A panel's template can extend a layout as well: a base panel shared by several panels.

### Texts

A template that extends a layout looks its texts up in its own bundle first, then in its layouts', from the one it names
out, then in the application's, as a Wicket page finds the properties of the pages it extends. Above, the layout's
`<title>` is the text `title`: each page gives its own in its bundle (`orders.ftl`: `title = Orders`), and the layout's
bundle (`layout.ftl`: `title = Shop`) gives the rest theirs. `Texts::check` checks the texts of each template the same
way, and of a layout's own template without its pages.

The layout above writes `<html lang="en">`, as a page that speaks English only does. In an application that speaks
several languages, a layout leaves `lang` out, and Bails writes the language each request is answered in, with
`dir="rtl"` for one written right to left (#252).

A component gives the page's `<html>` attributes of its own with `RenderContext::html_attribute` and
`append_html_attribute` (#262). This is how a bar on every page puts the whole page in a theme, without the layout's
`<html>` or the page's `<body>` being a component: `cx.append_html_attribute("class", "dark", " ")?`. They are written
when the whole page renders. An Ajax answer never replaces `<html>`, so a handler whose change shows there loads the
page anew (`cx.add_page()`).

### `<bails:head>`

A `<bails:head>` adds what it holds to the `<head>` of the page: a layout's, a page's or a panel's, anywhere in the
file but inside an element with a `bails:id`, outside `<bails:extend>` and `<bails:panel>` too. The page writes
them after the client, from the outermost layout in, then the panels' as they render, each template's once however many
times it renders.

It holds plain HTML and `<bails:message>`s, the texts of the template's component. A plain
`<link rel="stylesheet" href="…">` or `<script type="module" src="…"></script>` in it is asked for as components ask for
theirs (`Component::head`): each URL once on the page, and brought by an Ajax answer that shows the template, as a panel
shown by Ajax. The rest, such as the `<title>` or a `<meta>`, only the page writes.

A style sheet or a module in a file next to the template is asked for with `bails:asset` in the place of `href` or
`src` (#255), as Wicket's package resources:

```html
<bails:head>
  <link rel="stylesheet" bails:asset="cart.css">
  <script type="module" bails:asset="scripts/cart.js"></script>
</bails:head>
```

The macro compiles the file into the binary as an asset, as `asset!` does: named below the path of the template's
module, and served at a URL with a hash of its content, `/_bails/shop/cart/cart-<hash>.css`, which development mode
reads again when the file changes. The path is relative to the folder of the file the `<bails:head>` is in, the
layout's for a layout's head. A file next to it named as minified, `cart.min.css` for `cart.css`, is compiled in as
its minified form, which production serves in its place (#323). The assets of a template and its layouts are named by
their paths, so two files with one path do not compile. Every application serves them without being told: the macro registers them with `inventory`, as it
registers the texts the templates use for `Texts::check`. `inventory` registers on Linux, macOS, iOS, FreeBSD, Android,
Windows and WebAssembly; on WebAssembly, the module's constructors must run (`__wasm_call_ctors`), as `wasm-bindgen`
does. On another platform nothing is registered, and these URLs are not found: there, a template asks for an `asset!`
the application adds, with `Component::head` or `href`.

What every page needs, whatever its layout, or without one, such as a style sheet of the whole site, an icon, an
analytics script or a `<meta>`, the application adds itself (#182), with `AppBuilder::head`, and a `HeadDecorator` set
with `AppBuilder::head_decorator` sees and changes the items of every page, the layouts' among them, before they are
written; see [`crates/bails/src/head/mod.rs`](../crates/bails/src/head/mod.rs). The decorator moves the items around
the markup of the `<bails:head>`s, which stays where it is and which it does not see. In production, the items of
assets that are parts of a bundle become the bundle's, once (`AppBuilder::bundle`), the `<bails:head>`s' style sheets
and modules among them.

### What does not compile

Each with the file, line and column:

- a layout the path does not find, or one without `<bails:child/>`, or with two;
- `<bails:child/>` inside an element with a `bails:id`, whose component would own the page's components;
- an id both in a layout and in the template that extends it;
- a template that extends itself, or layouts that extend each other in a circle;
- `<bails:panel>` and `<bails:extend>` in one file;
- a `bails:asset` whose file is not there, whose path leaves the template's folder, which is on another element than a
  plain `<link rel="stylesheet">` or `<script type="module">`, or whose path names another file in a layout;
- a minified file next to an asset's, `cart.min.css`, that is not a file, or whose real path is outside the crate's
  directory, as through a symbolic link (#323).

## Composition

The layout has a slot, an element with an id, and a page's content is a panel there:

```html
<!-- src/frame.html -->
<html><body>
<header>Signed in as <span bails:id="user">Ana</span></header>
<main bails:id="content"></main>
</body></html>

<!-- src/orders_panel.html -->
<bails:panel><h1 bails:id="heading">Orders</h1></bails:panel>
```

```rust,ignore
#[template("frame.html")]
pub struct Frame;

#[template("orders_panel.html")]
pub struct OrdersPanel;

/// The frame around any page's content.
fn frame<C: Component<Shop>>(content: C) -> Frame<impl Component<Shop>, C> {
    Frame {
        user: Label::new(|shop: &Shop| shop.user.clone()),
        content,
    }
}

fn build(_shop: &Shop) -> Box<dyn Component<Shop>> {
    Box::new(frame(OrdersPanel {
        heading: Label::new(|shop: &Shop| format!("{} orders", shop.orders.len())),
    }))
}
```

The page's components are inside the slot: `content:heading`.

The [examples](../examples/) extend one layout, `examples/layout.html`, with no ids: it writes the `<html>` and the
`<head>` with the favicon's links, and its `<bails:child/>` stands where each page's `<body>` goes, so a page's body
can carry ids and classes of its own. A layout without ids needs no struct, and the pages' structs no field `layout`.

## Fragments

A slot that shows one piece of markup or another, as the state says, such as a row that shows its values or a form
that edits them, takes a panel for each, each in a file of its own. A fragment (#157), as Wicket's `Fragment`, keeps
them in the template that uses them: `<bails:fragment name="…">` marks markup that is not rendered where it is written,
but by a component the code puts in a slot.

```html
<!-- src/person.html -->
<h1>People</h1>
<p bails:id="person"></p>

<bails:fragment name="show"><b bails:id="name">Ana</b> <a bails:id="edit">Edit</a></bails:fragment>

<bails:fragment name="edit">
<form bails:id="form"><input bails:id="name"><button bails:id="save">Save</button></form>
</bails:fragment>
```

`#[template]` writes a struct for each fragment, named after it, in the module of the template's struct, where the
structs of its elements with nested ids go: `person_view::Show { name, edit }` and `person_view::Edit { form }`, the
form's own in `person_view::edit::Form { name, save }`, as a panel's template's in the module named after its struct.
Its fields are checked as a panel's: a missing component, or one for an id the fragment lacks, does not compile. The
struct is a component that renders the fragment inside the element of its slot, as a panel renders its template, so the
code chooses one with a plain `if` on the state, in a `Box<dyn Component<S>>`:

```rust,ignore
#[template("person.html")]
pub struct PersonView;

const PERSON: Handle = Handle::new();

fn person(people: &People) -> Box<dyn Component<People>> {
    if people.editing {
        Box::new(person_view::Edit {
            form: Form::new(person_view::edit::Form {
                name: TextField::new(lens!(People => name)),
                save: Button::new(|people: &mut People, cx: &mut EventContext<'_>| {
                    people.editing = false;
                    cx.add(&PERSON);
                }),
            }),
        })
    } else {
        Box::new(person_view::Show {
            name: Label::new(|people: &People| people.name.clone()),
            edit: Link::new(|people: &mut People, cx: &mut EventContext<'_>| {
                people.editing = true;
                cx.add(&PERSON);
            }),
        })
    }
}

fn build(people: &People) -> Box<dyn Component<People>> {
    Box::new(PersonView { person: person(people).handle(PERSON) })
}
```

The tree is built from the state for each request, the answer of an event too, so an Ajax update of the slot,
`cx.add(&PERSON)`, shows the other fragment. The fragment's components are below the slot's id, `person:form:name`,
for events, Ajax updates and the tester, as a panel's.

- A fragment is anywhere in the file, but inside an element with a `bails:id` or inside another fragment, outside
  `<bails:panel>` and `<bails:extend>` too, so a panel's file can keep its fragments next to the panel. Its `name`
  is unique in the file, and starts with a letter and holds ASCII letters, digits, `_` and `-`, as a `bails:id`.
- Its ids are a level of their own: they may repeat the template's.
- Its `<bails:message>`s are texts of the template it is written in, looked up as for a panel of that template: in the
  template's bundle, after the path from the fragment's component (`form-hint` for a text of `person:form`), or alone,
  then in its layouts' and the application's. `Texts::check` checks them so.
- It brings the template's `<bails:head>` with it, so a fragment an Ajax answer shows brings its style sheets.
- A layout's fragments are its own struct's: a template that extends the layout does not repeat them.
- A fragment of another file is a panel.

What does not compile, each with the file, line and column: two fragments with one name, or names that make one
struct; a fragment whose struct is the one of an element with nested ids at the template's level; a fragment inside an
element with a `bails:id`, inside a fragment, a `<bails:message>` or a `<bails:head>`; `<bails:child/>`,
`<bails:head>`, `<bails:panel>` or `<bails:extend>` inside a fragment; a fragment without its `name`.

## Enclosures

Markup around a component that should show only while the component does, such as a caption and its value, is an
enclosure (#158), as Wicket's `<wicket:enclosure>`. It has two forms. The element form writes no element of its own:

```html
<dl>
  <bails:enclosure child="phone"><dt>Phone</dt><dd bails:id="phone"></dd></bails:enclosure>
</dl>
```

The attribute form is an element without a `bails:id` that shows with its contents:

```html
<p class="chosen" bails:enclosure="email">The email: <a bails:id="email"></a></p>
```

The enclosure renders while its child is visible, and is left out, with all it holds, while it is not. Its child is
named in `child`, or in the attribute's value; without one it is the single `bails:id` inside it. A path through ids
names a component further down, `bails:enclosure="address:city"`, for an enclosure that shows with a component inside
another. The child's `is_visible` is asked once for each render: the enclosure and the child use the same answer.

The ids an enclosure holds are not a level of their own: they belong to the level around it, as if the enclosure were
not there, so its components are fields of the template's struct, and their paths do not name it. Enclosures nest, and
sit inside elements with a `bails:id` and inside fragments.

An Ajax update of the child alone, `cx.add(&email)`, shows or hides the enclosure too:

- The attribute form's element carries an id, the one written in the template or the child's markup id followed by
  `~enclosure` (`bails-page:email~enclosure`), and the update replaces the whole element. A hidden one leaves a
  placeholder with its id, `<template id="…" data-bails-placeholder>`, for the update that shows it.
- The element form writes no element to replace, so the update renders the closest component around it instead. At the
  page's own level, where no component is around it, the update cannot be done: in Development the answer is an error
  that names the enclosure's file, line and column; in Production the page renders anew, and a warning is logged once
  for each enclosure. Use the attribute form there.

A component inside a hidden enclosure is not rendered, so it is not on the page: an event, a resource request, a form
field or an announcement crafted for it is refused, or reaches nothing, as for a component that is not visible.

What does not compile, each with the file, line and column: an enclosure whose child is not a `bails:id` inside it, or
whose path goes through an id that does not hold the next one; an enclosure without a child that holds no `bails:id`,
or several; `bails:enclosure` on an element with a `bails:id`, whose own visibility already shows or hides it;
`child` on an element with `bails:enclosure`, an attribute other than `child` on `<bails:enclosure>`;
`<bails:child/>`, `<bails:head>` or a fragment inside an enclosure. A path that goes below a slot is checked when the
page renders, since the slot's component is chosen then.

## Which one

Inheritance is the shorter way for a page, and the one Wicket developers know: moving a Wicket page that extends a base
page (#35) keeps its markup and its components' paths. Composition does what inheritance cannot: a slot inside a
component, which can hide it or update it by Ajax; several slots; and content chosen while the page builds, a panel of
its own file or a fragment of the same file. An application can use both, a layout that pages extend, holding panels
and fragments in its slots.
