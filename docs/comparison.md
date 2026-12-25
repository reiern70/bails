# Bails and Apache Wicket

A technical comparison of Bails with [Apache Wicket](https://wicket.apache.org), whose ideas it is built on: how each
reuses code and markup, how each updates a page by Ajax, what one page costs in each, and where Bails is worse. It is
written by the people who write Bails, so it is partial by nature; corrections, by issue or pull request, are welcome.

**The versions compared.** Wicket's source is read at `72bd2c7547` of its `master`, 12.0.0-SNAPSHOT (November 2026); the
Wicket output shown and the benchmarks are of the release 11.0.0. What is said of Wicket holds for both, unless the text
names one. Bails is its `main` of December 2026.

[Bails for Wicket developers](for-wicket-developers.md) maps Wicket's classes to Bails one by one, and [Who Bails is
for](audience.md) says when to take it up.

## In short

- **Reuse works the same way.** A component is a template and its code, used many times under different ids; panels
  nest, pages extend layouts, behaviors decorate any component, models decouple a component from the data's place, and
  texts follow the component. Where Wicket reuses by subclassing, Bails reuses by functions and generics, checked when
  the crate compiles.
- **Ajax works the same way for the one who writes the page**: a handler changes the state and names the components to
  render again. What goes over the wire differs. Wicket's answer is XML with markup and JavaScript in it; Bails' is JSON
  with markup and data, and the client has no path that turns a string of the answer into code.
- **What is kept between requests differs.** Wicket keeps the page: its components and their models, serialized. Bails
  keeps a `serde` struct, the page's state, and builds the components from it for each request.

## Reuse

The examples are one small page written in both: an order with two addresses, inside the shop's layout. The Java
compiles against Wicket 11.0.0 and the Rust against Bails.

### Panels and models

A panel is a piece of markup with its components, which knows nothing of the page it is in. The address panel is written
once and used twice, for two places of the order.

```java
// Wicket
public class AddressPanel extends Panel {
    public AddressPanel(String id, IModel<Address> address) {
        super(id, new CompoundPropertyModel<>(address));
        add(new TextField<String>("street").setRequired(true));
        add(new TextField<String>("city").setRequired(true));
    }
}

// In the page
form.add(new AddressPanel("billing", order.map(Order::getBilling)));
form.add(new AddressPanel("shipping", order.map(Order::getShipping)));
```

```html
<!-- address.html, in Bails -->
<bails:panel>
<p><label>Street <input bails:id="street"></label></p>
<p><label>City <input bails:id="city"></label></p>
</bails:panel>
```

```rust
// Bails
#[template("address.html")]
struct AddressPanel;

fn address<S: 'static>(at: impl Lens<S, Target = Address> + Clone + 'static) -> impl Component<S> {
    AddressPanel {
        street: TextField::new(at.clone().then(lens!(Address => street))).required(),
        city: TextField::new(at.then(lens!(Address => city))).required(),
    }
}

// In the page
billing: address(lens!(Order => billing)),
shipping: address(lens!(Order => shipping)),
```

- Both give the fields the paths `billing:street` and `shipping:street`, and name the inputs after them, so the two
  panels never clash.
- `IModel` is what decouples Wicket's panel from the page. In Bails a `Model<S>` reads a value from the page's state
  `S`, and any closure `Fn(&S) -> T` is one; a `Lens<S>` reads and writes a place in it. The panel is generic in `S`, so
  it works in any page whose state holds an `Address` somewhere.
- `#[template]` reads the markup when the crate compiles and writes a struct with a field per `bails:id`. A component
  that is missing, or one the markup has no place for, is a compile error; in Wicket it is an exception when the page
  renders. A lens names a field the compiler checks; Wicket's `CompoundPropertyModel` finds `street` by reflection, from
  the component's id.
- Wicket's is shorter at the field: the id is the binding. In Bails each field names its lens.

### Markup inheritance

Both have a base page whose markup has a hole, and pages that fill it: `<wicket:child/>` and `<wicket:extend>` in
Wicket, `<bails:child/>` and `<bails:extend>` in Bails.

```java
// Wicket: the class hierarchy carries the markup
public abstract class Layout extends WebPage {
    public Layout() {
        add(new Label("user", () -> MySession.get().getUserName()));
    }
}

public class OrderPage extends Layout { /* OrderPage.html holds <wicket:extend> */ }
```

```html
<!-- order.html, in Bails: the template names its layout -->
<html><body>
<bails:extend layout="layout.html">
<form bails:id="form">…</form>
</bails:extend>
</body></html>
```

```rust
// Bails: the layout's components are a field of the page's struct
fn layout() -> Layout<impl Component<Order>> {
    Layout { user: Label::new(|order: &Order| order.user.clone()) }
}

Box::new(OrderView {
    layout: layout(),
    form: Form::new(/* … */),
    // …
})
```

Layouts extend layouts in both, and the layout's components sit at the page's level, so `user` is the path `user`. Bails
merges the files at compile time. Wicket's subclass gets the layout's components without naming them; Bails' page has to
fill its `layout` field, with one call to the function that builds them. The other way round, a panel with a slot, is
Wicket's `Border` and a generic struct in Bails; [Layouts](layouts.md) shows both, with fragments and enclosures, which
both frameworks have.

### Behaviors

A Wicket `Behavior` changes any component from outside, without subclassing it. In Bails every component has the methods
of `ComponentExt` (`set_attribute`, `append_attribute`, `visible_when`, `on`, `on_timer`, `ajax_attributes` and others),
and a reusable behavior is a function that takes a component and gives it back decorated.

```java
// Wicket
public class Highlighted extends Behavior {
    private final IModel<Boolean> when;

    public Highlighted(IModel<Boolean> when) {
        this.when = when;
    }

    @Override
    public void onComponentTag(Component component, ComponentTag tag) {
        if (when.getObject()) {
            tag.append("class", "highlighted", " ");
        }
    }
}

saved.add(new Highlighted(order.map(o -> o.getSaved() > 0)));
```

```rust
// Bails
fn highlighted<S: Send + 'static>(
    component: impl Component<S> + 'static,
    when: impl Model<S, Value = bool> + 'static,
) -> impl Component<S> {
    component.append_attribute("class", move |state: &S| when.get(state).then_some("highlighted"), " ")
}

saved: highlighted(Label::new(|order: &Order| order.saved), |order: &Order| order.saved > 0).handle(saved),
```

An `AjaxEventBehavior("change")` is `.on("change", |state, cx| …)`, also on any component. A Wicket behavior is an
object that can be added and removed while the page lives, and can write around the component's tag; Bails' decorations
are fixed as the tree is built, which happens anew for each request, and change the element only.

### Subclasses and functions

| Reuse in Wicket | In Bails |
|---|---|
| An anonymous subclass that overrides `onClick` | A closure: `Link::new(\|state, cx\| …)` |
| A subclass that overrides `isVisible`, `isEnabled` | `.visible_when(…)`, `.enabled_when(…)` |
| A subclass with more components or other defaults | A function that returns `impl Component<S>` |
| A factory method the subclass overrides (`newToolbar(id)`) | A function that returns the panel with its defaults, then `.with_toolbar(…)` |
| `send` and `onEvent`, for components that do not know each other | `cx.announce(value)` and `.on_announce::<T>(…)`, the payload typed |

For the fourth, `#[template]` writes a `with_<id>` method for each component of a panel, which replaces it by one of any
type and keeps the others:

```rust
// The panel, with its defaults
fn address_panel() -> AddressPanel<impl Component<Order>, impl Component<Order>> {
    AddressPanel {
        street: Label::new(|order: &Order| order.street.clone()),
        city: Label::new(|order: &Order| order.city.clone()),
    }
}

// A page that changes one part of it
address: address_panel().with_city(Link::new(|order: &mut Order, _| order.choosing_city = true)),
```

In Wicket the author offers a part by writing a factory method for it; here every part is offered, as long as the
function returns the panel's struct and not `impl Component<S>`, which hides its parts. The components inside an element
with a `bails:id` of its own have a struct with the same methods, and are replaced by giving that element's component
anew. [Reusing components](reusing-components.md) shows each way at length.

### Texts

Both look a text up from the component outwards, so a panel brings its texts and a page may replace them.

```properties
# Wicket: GuestbookPage.properties
form.name.Required=Please write your name.
thanks=Thank you for writing, ${name}!
```

```ftl
# Bails: guestbook.ftl, in Fluent
form-name-required = Please write your name.
thanks = Thank you for writing, { $name }!
```

`<wicket:message key="title"/>` is `<bails:message key="title">`. A page that extends a layout finds its own texts
first, then the layout's, then the application's, in both. Bails' texts are [Fluent](https://projectfluent.org), which
has plurals and selectors of its own, and `Texts::check` in a test finds the keys one language has and another lacks.
Wicket finds the `.properties` next to a class by itself; Bails' bundles are added to the application's `Texts`, a
library's too.

## Forms

Both bind fields to the data, convert, validate and show messages. Wicket's more particular form components have
counterparts:

| In Wicket | In Bails |
|---|---|
| `RadioGroup` with `Radio`, `CheckGroup` with `Check`, placed freely in the markup | `RadioGroup` with `Radio`, `CheckGroup` with `Check`, also in the rows of a list, and `CheckGroupSelector`, which checks them all |
| A subclass of `FormComponentPanel`: one value made of several fields | `FieldPanel`, given a function that splits the value into its parts and one that joins them |
| `Form.setDefaultButton`, the button Enter presses | `Form::default_button(&save)`, which works without JavaScript |
| `IFeedbackMessageFilter` | `FeedbackPanel`'s `of`, `within`, `at_least`, `only` and `matching` |
| `FencedFeedbackPanel` | `FeedbackPanel::fenced()` |

## Ajax without eval

### The handler

```java
// Wicket
add(new AjaxLink<Void>("again") {
    @Override
    public void onClick(AjaxRequestTarget target) {
        order.getObject().again();
        target.add(saved);
        target.appendJavaScript("Shop.flash('" + saved.getMarkupId() + "');");
    }
});
```

```rust
// Bails
again: Link::new(move |order: &mut Order, cx| {
    order.saved += 1;
    cx.add(&saved);
    cx.call_on(&saved, "shop.flash", |id| vec![id.into()]);
}),
```

Wicket's handler names the component by the object it kept, Bails' by its `Handle`, `saved`, which the page gave the
label with `.handle(saved)`; both find it wherever it is on the page. The two differ in the last line. Wicket's takes a
string of JavaScript. Bails' takes the name of a function and its
arguments as JSON values: there is no method that takes a script.

### How the click is bound

Wicket writes a script into the page for each Ajax behavior, which binds its element by id:

```html
<script type="text/javascript" nonce="07ZB…">
Wicket.Event.add(window, "domready", function(event) {
Wicket.Ajax.ajax({"u":"./page?0-1.0-again","c":"id1","e":"click","pd":true});;
…
```

A component that an answer renders again brings its binding script again, in the answer.

Bails writes attributes, and its client listens once, on the document:

```html
<a href="/?s=1020…&amp;e=again.click~Ipl…" data-bails-on-click>Again</a>
```

Nothing has to run for an element to work, so elements an answer adds work as soon as they are in the page. The
attributes of a call, such as a debounce or a channel, are JSON in `data-bails-ajax`, data again.

### What the server answers

The click above, answered by Wicket 11.0.0, as `text/xml` (the script's own `CDATA` markers left out):

```xml
<ajax-response>
  <component id="id3"><![CDATA[<span id="id3" class="highlighted">1</span>]]></component>
  <evaluate><![CDATA[<head xmlns:wicket="http://wicket.apache.org"><script type="text/javascript" nonce="07ZB…">
    (function(){Shop.flash('id3');})();
  </script></head>]]></evaluate>
</ajax-response>
```

And by Bails, as `application/json` (without the `bails:` attributes that development mode adds):

```json
{
  "v": 1,
  "state": "16667607810987461047.1~GiilTXM3aSVwLz0Rbby0o0RB9kHuWNuW",
  "url": "/?s=16667607810987461047.1",
  "updates": [{ "id": "bails-saved", "html": "<span class=\"highlighted\" id=\"bails-saved\">1</span>" }],
  "append": [{ "name": "shop.flash", "args": ["bails-saved"] }]
}
```

| In the answer | Wicket | Bails |
|---|---|---|
| A component's new markup | `<component>` | `updates`: an id and the element's HTML |
| Scripts and style sheets a component needs | `<header-contribution>`: markup, which may hold inline scripts | `head`: an object with a kind and a URL, never inline code |
| Script before the updates | `<priority-evaluate>`: JavaScript | `prepend`: names and arguments |
| Script after the updates | `<evaluate>`: JavaScript | `append`: names and arguments |
| The focus | JavaScript, in an `<evaluate>` | `focus`: an id |
| Going elsewhere | `<redirect>` | `redirect`, a URL the client checks to be `http:` or `https:` |

[The Ajax protocol](ajax-protocol.md#answer) has every field.

### How the client applies it

**Wicket**
([`wicket-ajax.js`](https://github.com/apache/wicket/blob/72bd2c7547d155b41085057d311ff684e6bd439b/wicket-core/src/main/java/org/apache/wicket/ajax/res/js/wicket-ajax.js),
the client of Wicket 12 without jQuery):

- A `<component>` goes to `Wicket.DOM.replace`, which replaces the element whole. Scripts in the new markup run: the
  client makes each `<script>` anew.
- An `<evaluate>` is run by making a `<script>` element, setting its text to the code and adding it to the head, with
  the nonce the answer gave it. That is not `eval()`, but it does the same work: a string from the answer becomes code.
- Call listeners and dynamic parameters reach the client as functions written into the binding script. One that comes as
  a string is compiled with `new Function(…)`; a policy without `'unsafe-eval'` refuses that.

**Bails** ([`client/src`](../client/src/)), in order:

1. The scripts and style sheets of `head` that the page lacks are added as elements with a URL, and the client waits for
   them. A URL that is not `http:` or `https:` is skipped, so no `data:` or `javascript:` URL is ever code.
2. `prepend` is called, and the promises its functions return are waited for.
3. Each update's HTML is parsed in a `<template>`, where scripts are inert, and the page's element is morphed into it:
   the nodes that stay are kept, with the focus, the caret and what the user typed
   ([How an Ajax answer updates the page](updates.md)). A `<script>` in the HTML never runs.
4. The focus moves, and `append` is called.

The client's source has no `eval`, no `new Function` and no `<script>` with a text. It does write `innerHTML`, into the
detached `<template>` of step 3 and into documents of its own.

### How script calls are replaced

The application's code is in its own files, and registers by name what the server may call:

```js
// /assets/shop.js
Bails.register('shop.flash', (id) => { /* … */ });
```

The client keeps the functions in a map. A call looks its name up and passes the arguments, parsed from JSON; a name
that nobody registered is logged, and nothing happens. So the answer can choose among the functions the page offers, and
cannot bring one of its own. In place of Wicket's other uses of script in the answer:

| Wicket | Bails |
|---|---|
| `appendJavaScript`, `prependJavaScript` | `cx.call(name, args)`, `cx.prepend_call(name, args)` |
| `OnDomReadyHeaderItem` to start a widget | A script file that starts the page's as it loads, and an update's with `Bails.onNodeAdded(fn)` |
| `AjaxCallListener` with script for a precondition, success and so on | `.ajax_call_listener("name")`, its handlers registered with `Bails.ajaxCallListener("name", { … })` |
| `getDynamicExtraParameters()` returning script | `.dynamic_params("name")`, registered with `Bails.parameters("name", fn)` |

A value in an argument stays a value. In Wicket, whoever writes `"Shop.flash('" + name + "')"` has to escape `name` for
JavaScript, and forgetting it is a cross-site scripting hole; here there is no string to break out of.

The price is an extra step: a one-line `appendJavaScript` becomes a registered function in a file, and a library's
widget needs a script that registers itself.

### Content Security Policy

Both send a strict policy by default, with a nonce. These are the two defaults:

```text
# Wicket
default-src 'none'; script-src 'strict-dynamic' 'nonce-…'; style-src 'nonce-…'; img-src 'self'; connect-src 'self';
font-src 'self'; manifest-src 'self'; child-src 'self'; base-uri 'self'; frame-src 'self'

# Bails
default-src 'self'; script-src 'self' 'nonce-…'; style-src 'self' 'nonce-…'; img-src 'self' data:; object-src 'none';
base-uri 'self'; frame-ancestors 'self'
```

- Neither needs `'unsafe-inline'` or `'unsafe-eval'`. Wicket has sent a strict policy since version 9, so this is not a
  matter of secure against insecure.
- Wicket's Ajax needs the nonce in the answers: their inline scripts carry the page's nonce, so the page keeps one nonce
  for its answers, and whoever can write into an answer's script runs it. Bails' answers carry no nonce, because
  nothing in them is a script; the client puts the page's nonce on the script files it adds.
- Wicket's `'strict-dynamic'` lets the scripts it trusts load others from anywhere, and ignores the hosts listed. Bails
  allows its own origin and the nonce; another host has to be named.
- Wicket 12 can also require Trusted Types (`require-trusted-types-for 'script'`), through a policy that passes the
  server's markup and scripts on unchanged. Bails has no Trusted Types policy yet, so its client does not run on a page
  that requires them.

## Several servers

Wicket's default page store keeps a page on the server that made it, so behind a load balancer its applications usually
keep sticky sessions, and replicate the session or share a page store for a user to survive a server's loss. Bails
needs no sticky sessions once the servers share the application's secret, a state store (SQL, Redis, or sealed in the
page) and a session store: any server loads a page's state and builds its components for the request. The sealed store
also needs a shared record of spent renders, and server push a shared bus. [Hosting Bails on several
servers](hosting.md) says what to share and how to deploy.

Measured on [the benchmarks' page](benchmarks.md#several-servers), 10,000 components, with two servers on one machine
and one user, an Ajax click that updates one row:

| | Click, p50 | Between servers, per click |
|---|---:|---:|
| Bails, one server, memory store | 0.30 ms | – |
| Bails, no sticky sessions, Redis | 0.85 ms | 12.9 KB |
| Bails, no sticky sessions, sealed state, spent renders in Redis | 0.49 ms | 104 B |
| Wicket, one server | 10.42 ms | – |
| Wicket, no sticky sessions, sessions replicated with their page | 26.31 ms | 653 KB |
| Wicket, sticky sessions, sessions replicated with their page | 24.70 ms | 653 KB |
| Wicket, sticky sessions, sessions replicated without their page | 26.42 ms | 2.7 KB |

Sharing makes Bails' click up to 2.8 times as long, and it stays under a millisecond. Wicket's replication, Tomcat's,
sends the serialized page with each click, or, with Wicket's default page store, leaves it out: the other server then
has the session but starts the page again. Sticky sessions gain little, as replicating drops the live page Wicket would
have used for the next click. An update of all 2,000 rows narrows the difference: 15.20 ms with Redis against 50.62 ms.
No network was between the servers; one would add to both, and more to Wicket in turns, which waits for its 653 KB.

### The sealed state

With `SealedStore` the server keeps no page state. It writes the state into the page, as a token in the page's URLs,
its forms and what the client sends, and each event brings it back:

- **Signed or encrypted.** A signed token (HMAC-SHA256) can be read by whoever has the page, but not changed: a changed
  one is refused. An encrypted one (ChaCha20-Poly1305) can be neither read nor changed. Encrypt a state that holds
  anything the user should not see.
- **Bound and short-lived.** The token holds its session and when it expires. In another session, or after that time, it
  finds nothing and the page starts again.
- **Keys rotate.** A token names its key. The first key of the list seals, and every key still in it opens, so a new key
  goes first and the old one is removed once its tokens have expired.
- **What the server still keeps** is which renders were already used, so a double submit runs once. Servers without
  sticky sessions share that record, a `SpentSet` in Redis or SQL: a mark for each, the 104 bytes above, and, while the
  token is short, a sealed note of it, 372 bytes in all, so that the second submit goes where the first one went. With a
  longer token the second submit goes to the page as it was. The session can be sealed too, in a cookie.

What it costs is the browser's traffic. The token is the state in base64, a third larger, with about 150 bytes more: 165
bytes for a fresh benchmarks' page, 8.0 KB for its 5.9 KB of state. A click sends it once and gets the new one once.
For a small state that is nothing to notice. For a large one, from one mobile connection to the live demo, 8 KB more to
send took the median answer from 178 to 183 ms, under 3%, in 20 requests each way; the demo does not run the sealed
store, and the download was not measured. A full render holds the token twice and not in each link: with 8.0 KB of
it the page of 2,001 links is 473 KB, 68 KB gzipped ([#999](https://github.com/reiern70/bails/issues/999)). Only a
browser without JavaScript gets it in every link, 16.5 MB there, so the links work. So seal a small state, such as a filter, a page number or an order, and keep a large one in Redis or SQL.

## Benchmarks

[Benchmarks](benchmarks.md) measures one page written in both, 2,000 rows of 10,000 components, on one machine, with one
user and the data in memory. The times are the server's, at the median. Wicket is 11.0.0 on Jetty 12.1 with its default
page store.

| | Bails | Wicket |
|---|---:|---:|
| First GET | 9.81 ms | 28.11 ms |
| Ajax click on one row | 0.20 ms | 9.07 ms |
| Ajax update of all 2,000 rows | 11.65 ms | 34.77 ms |
| State kept per page | 9 B to 5.9 KB | 621 to 680 KB |
| Resident memory with 1,000 sessions holding the page | 14 MB | 3,851 MB (1,066 MB of heap in use) |
| Startup to the first answer | 16 ms | 1,501 ms |
| The page's HTML, gzipped | 58.2 KB | 31.0 KB |

Bails' numbers are the latest measured of each, so they are not of one run or one commit. The first GET and the click
are of [#851](../bench/results/2026-12-16-851-child/after-off/summary.md); the first GET took 2.92 ms before components
had loaders and presence hooks. The update of all the rows is of [the several servers'
run](benchmarks.md#several-servers), on one of them; it took 3.20 ms before those hooks. The state, the memory and the
startup are of the [first run](benchmarks.md#in-short), and Wicket's numbers are all of that run.

Most of Wicket's time on a click is serializing the page, which Bails does not do. Its heap was fixed at 4 GB, so its
resident memory follows the collector more than its need.

On [ordinary pages with PostgreSQL](benchmarks.md#an-ordinary-application-with-postgresql) the difference is much
smaller: about a millisecond for the user, and 1.5 to 3.1 times less CPU in Bails with its pages in memory. With them in
files too, as Wicket keeps its own, Bails takes more CPU than Wicket on a form or a single button. On a mix of pages both
take about the same requests a second before p99 passes 50 ms, as the database is full first; for that a page with a data
table says what its events need (`DataPage::load_for_event`), or its rows are read twice on each. The benchmarks say [what
they do not cover](benchmarks.md#what-this-part-does-not-cover-yet).

## Where Bails is worse

- **It is young and small.** Its first release, 0.1.0, is of December 2026, and the interfaces still change. One
  person writes it. Wicket has twenty years of use, many committers, books, a community and the Java ecosystem.
- **Fewer components.** Wicket has its own large set and Wicketstuff's; Bails has the basic ones, forms, a data table
  and the widgets of `antilia-widgets`.
- **No overriding.** `with_<id>` replaces a component of a ready-made panel, not a method of one. Behavior that its
  author did not make a parameter cannot be changed from outside, nor can a part of a panel returned as
  `impl Component<S>`; a Wicket subclass overrides any method that is not private or final.
- **Components are compiled.** In development a change of markup or of texts alone is read again. A change to a
  template's components is a rebuild, with Rust's compile times; in Wicket it is a change of Java, which a hot swap may
  take without a restart.
- **More ceremony for small scripts.** There is no `appendJavaScript`: each call needs a registered function.
- **Larger pages.** Each link carries the page's state and a random key, so that it works without JavaScript: 58 KB
  gzipped for the benchmarks' page against Wicket's 31 KB, though Wicket writes a script for each link.
- **No Trusted Types**, as said above.
- **Missing features.** [The guide lists them](for-wicket-developers.md#what-is-still-missing). `cargo bails-convert`
  converts the templates and the texts of a Wicket application and writes a skeleton of each page; the logic is [moved by
  hand](migrating-from-wicket.md), page by page ([#35](https://github.com/reiern70/bails/issues/35)).

Both share one limit: every interaction is a round trip to the server, unless a widget's own script handles it.

---

Apache Wicket and Wicket are trademarks of the [Apache Software Foundation](https://www.apache.org). Bails is built on
the ideas of Apache Wicket; it is not a project of the Apache Software Foundation, nor endorsed by it.
