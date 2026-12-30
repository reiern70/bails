# Reusing components

Wicket reuses a component by subclassing it: an anonymous subclass overrides `onClick()`, another `isVisible()`, and a
panel lets its subclasses override the factory methods that make its parts. Rust has no subclasses. This page shows
what takes their place in Bails:

| To | In Wicket | In Bails |
|---|---|---|
| Change one part of a ready-made panel | A factory method, overridden | [A function with the defaults, then `with_<id>`](#a-panel-with-defaults-and-with_id) |
| Say what a click does | An anonymous subclass that overrides `onClick()` | [A closure](#closures-for-behavior) |
| Hide, disable or mark a component | Overridden `isVisible()`, `isEnabled()`, `onComponentTag()` | [`ComponentExt`](#componentext-on-any-component) |
| Offer a family of parts to change | An abstract class with factory methods | [A trait with default methods](#a-trait-with-default-methods) |
| Name a small piece used in many places | A small subclass, or a `Panel` | [A function, or a panel](#functions-and-panels) |
| Add to what a component does | A subclass that calls `super` | [A `Behavior`, or a component around another](#a-component-around-another) |

The examples are one program, the page of an order, which CI compiles and runs as doc tests (`examples/guide`). They
share these imports and this state:

```rust
use bails::behavior::{Behavior, Tag};
use bails::{
    App, BoxFuture, Children, ChildrenOf, Component, ComponentExt, Container, Event, EventContext, Label, Link, Markup,
    Mode, Page, PageContext, RenderContext, Result, WithChildren, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Order {
    customer: String,
    street: String,
    city: String,
    boxes: u32,
    choosing_city: bool,
    sent: bool,
    log: Vec<String>,
}
```

## A panel with defaults, and `with_<id>`

`#[template]` writes a struct with a field for each `bails:id` of the template, and a field takes a component of any
type. So any part of a panel can be another component. The panel's author adds a function that fills in the defaults:

```html
<!-- src/address_panel.html -->
<bails:panel>
<span bails:id="street">Calle 50</span>, <b bails:id="city">Panamá</b> <a href="#" bails:id="change">Change</a>
</bails:panel>
```

```rust
#[template("address_panel.html")]
struct AddressPanel;

fn address_panel() -> AddressPanel<impl Component<Order>, impl Component<Order>, impl Component<Order>> {
    AddressPanel {
        street: Label::new(|order: &Order| order.street.clone()),
        city: Label::new(|order: &Order| order.city.clone()),
        change: Link::new(|order: &mut Order, _| order.choosing_city = true),
    }
}
```

Whoever uses the panel takes it as it is, or replaces the parts that differ. The struct has a method `with_<id>` for
each field, which puts another component there, of any type, and keeps the rest:

```rust
fn billing_address() -> impl Component<Order> {
    address_panel()
        .with_city(Label::new(|order: &Order| order.city.to_uppercase()))
        .with_change(Label::new(|_: &Order| "As on the invoice"))
}
```

The method is named after the field: `bails:id="first-name"` gives the field `first_name` and the method
`with_first_name`.

In Wicket the author decides which parts can change, by writing a `newCity(id)` for each. Here all of them can, as long
as the function returns the panel's struct. One that returns `impl Component<Order>`, as `billing_address` does, hides
its parts: nobody can replace them, and its author is free to rename them.

### The components inside an element

An element with a `bails:id` that holds other `bails:id`s has a struct of its own, in a module named after the
template's struct, with the same methods. To replace a part inside it, give the element's component anew:

```html
<!-- src/customer_panel.html -->
<bails:panel>
<h2 bails:id="name">Ana</h2>
<p bails:id="actions"><a href="#" bails:id="call">Call</a> <a href="#" bails:id="block">Block</a></p>
</bails:panel>
```

```rust
#[template("customer_panel.html")]
struct CustomerPanel;

fn customer_actions() -> customer_panel::Actions<impl Component<Order>, impl Component<Order>> {
    customer_panel::Actions {
        call: Link::new(|order: &mut Order, _| order.log.push("called".into())),
        block: Link::new(|order: &mut Order, _| order.log.push("blocked".into())),
    }
}

fn customer_panel<Call, Block>(actions: customer_panel::Actions<Call, Block>) -> impl Component<Order>
where
    Call: Component<Order>,
    Block: Component<Order>,
{
    CustomerPanel {
        name: Label::new(|order: &Order| order.customer.clone()),
        actions: Container::new(actions),
    }
}

fn customer_without_block() -> impl Component<Order> {
    customer_panel(customer_actions().with_block(Container::empty().visible_when(|_: &Order| false)))
}
```

The page's author writes `customer_panel(customer_actions())` for the panel as it is.

A function that gives back a part whose components nobody replaces does not spell out their types, however many and
however deep they are (#1852). It names the element's struct alone, in `ChildrenOf`: the components inside the element
are `impl Children<S> + ChildrenOf<…>`, as those of a list's row, and the component with them inside is
`impl Component<S> + WithChildren<Children: ChildrenOf<…>>`, as a form or a dialog. So a long `build` parts into
functions:

```rust
fn call_and_block() -> impl Children<Order> + ChildrenOf<customer_panel::Actions> {
    customer_actions()
}

fn call_and_block_line() -> impl Component<Order> + WithChildren<Children: ChildrenOf<customer_panel::Actions>> {
    Container::new(call_and_block())
}

fn customer_in_parts() -> impl Component<Order> {
    CustomerPanel {
        name: Label::new(|order: &Order| order.customer.clone()),
        actions: call_and_block_line(),
    }
}
```

`impl Component<S>` alone hides that the component renders others inside it, so it does not go where the template has
nested `bails:id`s, and the compiler says what to write instead.

## Closures for behavior

What a subclass would do in `onClick()`, a closure does, given to the component when it is made. A function that takes
the closure leaves the behavior to its caller, and may add its own around it, as a class that calls an abstract method:

```rust
/// A link that does nothing once the order was sent.
fn change_link(
    change: impl Fn(&mut Order, &mut EventContext<'_>) + Send + Sync + 'static,
) -> impl Component<Order> {
    Link::new(move |order: &mut Order, cx: &mut EventContext<'_>| {
        if !order.sent {
            change(order, cx);
        }
    })
}

fn send_link() -> impl Component<Order> {
    change_link(|order, _| order.sent = true)
}
```

The same holds for what a component shows: `Label::new` takes a closure that reads the state, where Wicket overrides
`getObject()` of a model.

## `ComponentExt` on any component

`ComponentExt` gives every component, also one a function returned, the methods that change it from outside. They take
the place of overriding `isVisible()`, `isEnabled()` and `onComponentTag()`:

```rust
fn sent_link() -> impl Component<Order> {
    send_link()
        .enabled_when(|order: &Order| order.boxes > 0)
        .set_attribute("title", |_: &Order| "Sends every box at once")
        .class_when("urgent", |order: &Order| order.boxes > 10)
}
```

`visible_when` hides a component, `on("change", …)` answers another event of its element, and `on_before_render` runs
before it renders; the documentation of `ComponentExt` has them all. Each gives back the component with the change
around it, so they add up. A set of them used often is a function that takes a component and returns it:

```rust
fn once_sent<C: Component<Order> + 'static>(component: C) -> impl Component<Order> {
    component
        .visible_when(|order: &Order| order.sent)
        .append_attribute("class", |_: &Order| "sent", " ")
}
```

## A trait with default methods

A Wicket base page may have several factory methods, `newTitle(id)`, `newToolbar(id)`, each with a default, and its
subclasses override some. A trait does the same: each method returns a component, and a method with a default, as the
template method of the base class, puts them together:

```html
<!-- src/screen.html -->
<bails:panel>
<h1 bails:id="title">Title</h1>
<div bails:id="toolbar"></div>
</bails:panel>
```

```rust
#[template("screen.html")]
struct ScreenView;

trait Screen {
    fn title() -> impl Component<Order> + 'static {
        Label::new(|order: &Order| format!("Order of {}", order.customer))
    }

    fn toolbar() -> impl Component<Order> + 'static {
        Label::new(|_: &Order| "Nothing to do")
    }

    fn screen() -> Box<dyn Component<Order>> {
        Box::new(ScreenView {
            title: Self::title(),
            toolbar: Self::toolbar(),
        })
    }
}

/// The screen as it is.
struct Plain;

impl Screen for Plain {}

/// The screen with another toolbar.
struct Warehouse;

impl Screen for Warehouse {
    fn toolbar() -> impl Component<Order> + 'static {
        Label::new(|order: &Order| format!("To load: {}", order.boxes))
    }
}
```

Two things differ from a subclass. An overriding method cannot call the default it replaces, as `super.newToolbar(id)`
does; put what both need in a function. And such a trait is chosen by type, `Warehouse::screen()`, not through `dyn
Screen`, as its methods return `impl Component`.

Use a trait when several parts change together, for each kind of screen. For one part on one page, `with_<id>` is less
code.

## Functions and panels

A small piece used in many places needs no type of its own. A function that returns `impl Component<S>` names it:

```rust
fn boxes_label() -> impl Component<Order> {
    Label::new(|order: &Order| match order.boxes {
        1 => "1 box".to_owned(),
        boxes => format!("{boxes} boxes"),
    })
}
```

A piece with markup of its own is a panel. To use it on pages with different states, make the function generic over the
state, and let the caller say where its value is, with a lens:

```html
<!-- src/stepper.html -->
<bails:panel>
<a href="#" bails:id="less">−</a> <span bails:id="count">1</span> <a href="#" bails:id="more">+</a>
</bails:panel>
```

```rust
use bails::{Lens, lens};

#[template("stepper.html")]
struct Stepper;

/// A number with a link that takes one off and one that adds one, up to `most`.
fn stepper<S: 'static>(number: impl Lens<S, Target = u32> + Clone + 'static, most: u32) -> impl Component<S> {
    let (less, more) = (number.clone(), number.clone());
    Stepper {
        less: Link::new(move |state: &mut S, _: &mut EventContext<'_>| {
            if let Some(number) = less.get_mut(state) {
                *number = number.saturating_sub(1);
            }
        }),
        count: Label::new(move |state: &S| number.get(state).copied().unwrap_or_default()),
        more: Link::new(move |state: &mut S, _: &mut EventContext<'_>| {
            if let Some(number) = more.get_mut(state) {
                *number = (*number + 1).min(most);
            }
        }),
    }
}

fn boxes_stepper() -> impl Component<Order> {
    stepper(lens!(Order => boxes), 20)
}
```

### A part a handler renders again

The links of `stepper` change the state and name no component, so the browser loads the page anew: right for a number
that other parts of the page show too. One that shows nowhere else can render alone. In a page's own code the handler
names it by a [`Handle`](updates.md#which-component-a-handler-names), `cx.add(&COUNT)`. The part of a piece that many
pages use is better named by where it is from the component that was clicked:

```rust
/// The same number, for a page that shows it nowhere else: a click renders the count alone.
fn quiet_boxes_stepper() -> impl Component<Order> {
    Stepper {
        less: Link::new(|order: &mut Order, cx: &mut EventContext<'_>| {
            order.boxes = order.boxes.saturating_sub(1);
            cx.add_beside("count");
        }),
        count: Label::new(|order: &Order| order.boxes).with_markup_id(),
        more: Link::new(|order: &mut Order, cx: &mut EventContext<'_>| {
            order.boxes += 1;
            cx.add_beside("count");
        }),
    }
}
```

`add_beside` means the `count` next to the link, `add_child` a component inside the one whose event runs, and `add_self`
that one. A handle made in such a function would be the same in every copy of the piece. In a piece that can hold
another of its kind, as a panel in a panel, the same part of both could then be equally near to the link, and both would
be updated. `.with_markup_id()` gives the count the id its update finds it by, which `.handle(…)` does by itself.

A piece that surrounds markup the page writes, as Wicket's `Border`, is a `Border`; [Layouts](layouts.md) shows how
pages share what is around them.

## A component around another

A subclass that adds to a component calls `super` for the rest. When what it adds is attributes, head items or events of
the element, or work before and after the render, a `Behavior` holds it as one object, for any component:

```rust
struct Hint(&'static str);

impl<S> Behavior<S> for Hint {
    fn tag(&self, _state: &S, tag: &mut Tag<'_, '_>) -> Result<()> {
        tag.set("title", self.0);
        Ok(())
    }
}

fn hinted_boxes() -> impl Component<Order> {
    boxes_label().with_behavior(Hint("What the order takes in the lorry"))
}
```

To change what the component itself does, write a component that holds it and delegates. This one keeps a log of the
clicks, then lets the component it holds answer them:

```rust
struct Logged<C>(C);

impl<C: Component<Order>> Component<Order> for Logged<C> {
    fn render(&self, markup: &Markup, order: &Order, cx: &mut RenderContext<'_>) -> Result<()> {
        self.0.render(markup, order, cx)
    }

    fn is_visible(&self, order: &Order) -> bool {
        self.0.is_visible(order)
    }

    fn is_enabled(&self, order: &Order) -> bool {
        self.0.is_enabled(order)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        order: &'a mut Order,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        order.log.push(format!("{} on {}", event.name(), cx.path()));
        self.0.on_event(event, order, cx)
    }
}
```

In a subclass, what is not overridden stays as it was. Here it is the other way round: a method of `Component` that the
wrapper does not hand on has its default, whatever the component inside does. `Logged` suits a link without components
inside it. One that holds others also needs `child` and `for_each_child`, and a form's field `form_part`, `control_id`
and `has_markup_id`. So prefer a closure, `ComponentExt` or a `Behavior` where one will do, as they hand on everything,
and put them around the wrapper, not inside: `Logged(link).visible_when(…)`.

## The page

The page puts the pieces together:

```html
<!-- src/order.html -->
<!DOCTYPE html>
<html>
<head><title>Order</title></head>
<body>
<p bails:id="shipping"></p>
<p bails:id="billing"></p>
<div bails:id="customer"></div>
<p><span bails:id="boxes"></span> <span bails:id="summary">1 box</span></p>
<p><a href="#" bails:id="send">Send</a> <b bails:id="thanks">On its way</b> <small bails:id="log"></small></p>
<div bails:id="screen"></div>
</body>
</html>
```

```rust
#[template("order.html")]
struct OrderView;

struct OrderPage;

impl Page for OrderPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            customer: "Ana".into(),
            street: "Calle 50".into(),
            city: "Panamá".into(),
            boxes: 1,
            ..Order::default()
        })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            shipping: address_panel(),
            billing: billing_address(),
            customer: customer_without_block(),
            boxes: boxes_stepper(),
            summary: hinted_boxes(),
            send: Logged(sent_link()),
            thanks: once_sent(Label::new(|_: &Order| "On its way")),
            log: Label::new(|order: &Order| order.log.join(", ")),
            screen: Warehouse::screen(),
        })
    }
}
```

and a test drives it with the tester, by the paths of the parts, which are the same whatever component fills them:

```rust
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let app = App::builder().mount::<OrderPage>("/").mode(Mode::Development).build();
    let mut tester = Tester::new(app);

    tester.start::<OrderPage>(()).await;
    tester
        .assert_text("shipping:city", "Panamá")
        .assert_text("billing:city", "PANAMÁ")
        .assert_text("billing:street", "Calle 50")
        .assert_visible("customer:actions:call")
        .assert_invisible("customer:actions:block")
        .assert_text("screen:title", "Order of Ana")
        .assert_text("screen:toolbar", "To load: 1")
        .assert_attribute("summary", "title", "What the order takes in the lorry")
        .assert_invisible("thanks");

    tester.click("boxes:more").await;
    tester.assert_text("boxes:count", "2").assert_text("summary", "2 boxes");

    tester.click("send").await;
    tester.assert_visible("thanks").assert_text("log", "click on send");
}
```
