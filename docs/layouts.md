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

### `<bails:head>`

A `<bails:head>` adds what it holds to the `<head>` of the page: a layout's, a page's or a panel's, anywhere in the
file but inside an element with a `bails:id`, outside `<bails:extend>` and `<bails:panel>` too. The page writes
them after the client, from the outermost layout in, then the panels' as they render, each template's once however many
times it renders.

It holds plain HTML and `<bails:message>`s, the texts of the template's component. A plain
`<link rel="stylesheet" href="…">` or `<script type="module" src="…"></script>` in it is asked for as components ask for
theirs (`Component::head`): each URL once on the page, and brought by an Ajax answer that shows the template, as a panel
shown by Ajax. The rest, such as the `<title>` or a `<meta>`, only the page writes.

### What does not compile

Each with the file, line and column:

- a layout the path does not find, or one without `<bails:child/>`, or with two;
- `<bails:child/>` inside an element with a `bails:id`, whose component would own the page's components;
- an id both in a layout and in the template that extends it;
- a template that extends itself, or layouts that extend each other in a circle;
- `<bails:panel>` and `<bails:extend>` in one file.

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

## Which one

Inheritance is the shorter way for a page, and the one Wicket developers know: moving a Wicket page that extends a base
page (#35) keeps its markup and its components' paths. Composition does what inheritance cannot: a slot inside a
component, which can hide it or update it by Ajax; several slots; and content chosen while the page builds. An
application can use both, a layout that pages extend, holding panels in its slots.
