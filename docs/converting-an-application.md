# Converting a Wicket application, step by step

This page converts a small Wicket application whole: a help desk with a layout, a list of tickets that closes them by
Ajax, and a form that edits one. Each step shows what a tool does, what is left to you, and where the details are.

Read it once with the example, then do the same steps on your own application, a page at a time. For a large one, first
read [Moving a Wicket application to Bails](migrating-from-wicket.md), which keeps Wicket and Bails running side by side
behind one address while the pages move.

1. [Take stock](#1-take-stock)
2. [Make the crate](#2-make-the-crate)
3. [Convert the templates](#3-convert-the-templates)
4. [Convert the texts](#4-convert-the-texts)
5. [Write the skeletons of the pages](#5-write-the-skeletons-of-the-pages)
6. [Bring the services](#6-bring-the-services)
7. [The layout](#7-the-layout)
8. [A page that shows data](#8-a-page-that-shows-data)
9. [A page with a form](#9-a-page-with-a-form)
10. [The application class](#10-the-application-class)
11. [The tests](#11-the-tests)
12. [A whole application, and what it took](#12-a-whole-application-and-what-it-took)
13. [Checklist for each page](#checklist-for-each-page)

What Bails has a tool for is steps 3 to 5: the templates, the texts and a skeleton of each page. The rest, from step 6
on, is what you write into the skeletons.

The Rust of this page is one program, which CI compiles and runs as doc tests (`examples/guide`), and CI runs the
converter on the Wicket templates and texts shown and compares what it writes.

## 1. Take stock

List what the application has, as it decides the order of the work and what to look up:

```sh
grep -rn "mountPage\|mountResource" src/main/java                  # the URLs, which stay the same
grep -rlE "extends (WebPage|BasePage)" src/main/java               # the pages
grep -rlE "extends (Panel|Border|FormComponentPanel)" src/main/java
grep -rhoE "extends [A-Z][A-Za-z]*(Behavior|Validator|Converter|Model)\b" src/main/java | sort | uniq -c
cargo bails-convert templates src/main/java src/main/resources     # what the templates leave to do; writes nothing
cargo bails-convert texts src/main/java src/main/resources         # and the texts
cargo bails-convert pages src/main/java src/main/resources         # and the pages, with what has no skeleton
```

The last three are the commands of steps 3 to 5. Look up each thing found in the table
[At a glance](for-wicket-developers.md#at-a-glance), and first of all in
[What has no equivalent](for-wicket-developers.md#what-has-no-equivalent-and-why). Then start with the layout and the
panels the most pages use, go on with a simple page, and leave the sign-in for last.

The help desk has two pages in a layout:

```java
public class HelpDeskApplication extends WebApplication {
    @Override
    public Class<? extends Page> getHomePage() {
        return TicketsPage.class;
    }

    @Override
    protected void init() {
        super.init();
        mountPage("/ticket/${id}", TicketPage.class);
    }
}
```

## 2. Make the crate

```sh
cargo new helpdesk
cd helpdesk
cargo add --git https://github.com/reiern70/bails bails bails-axum
cargo add --git https://github.com/reiern70/bails --dev bails-test
cargo add axum
cargo add serde --features derive
cargo add tokio --features macros,net,rt-multi-thread
```

Bails comes from its repository here, as the converter writes markup that is newer than the version 0.1.0 of crates.io,
such as `<bails:label>`. These are the imports of the whole page:

```rust
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::Router;
use bails::form::{FormTextsExt, Length, Level};
use bails::{
    App, Args, Button, Component, ComponentExt, Container, DataPage, Error, ErrorKind, EventContext, FeedbackPanel,
    Form, Handle, Label, Link, ListView, Loaded, Mode, Page, PageContext, PageLink, Result, TextArea, TextField, Texts,
    lens, template,
};
use bails_axum::RouterExt;
use serde::{Deserialize, Serialize};
```

## 3. Convert the templates

These are the help desk's:

```xml
<!-- com/acme/helpdesk/BasePage.html -->
<!DOCTYPE html>
<html lang="en" xmlns:wicket="http://wicket.apache.org">
<head>
<meta charset="utf-8">
<title><wicket:message key="page.title">Help desk</wicket:message></title>
</head>
<body>
<p><a wicket:id="home">All tickets</a></p>
<wicket:child/>
</body>
</html>
```

```xml
<!-- com/acme/helpdesk/TicketsPage.html -->
<wicket:extend>
<h1><wicket:message key="page.title">Open tickets</wicket:message></h1>
<ul wicket:id="messages"></ul>
<table wicket:id="list">
<tr wicket:id="tickets">
<td><a wicket:id="edit"><span wicket:id="subject">The printer is on fire</span></a></td>
<td><a href="#" wicket:id="close"><wicket:message key="close">Close</wicket:message></a></td>
</tr>
</table>
</wicket:extend>
```

```xml
<!-- com/acme/helpdesk/TicketPage.html -->
<wicket:extend>
<h1><wicket:message key="page.title">A ticket</wicket:message></h1>
<ul wicket:id="messages"></ul>
<form wicket:id="form">
<p><label wicket:for="subject"><wicket:label key="form.subject"/></label> <input wicket:id="subject"></input></p>
<p><textarea wicket:id="details" wicket:message="placeholder:details.hint"></textarea></p>
<p><button wicket:id="save"><wicket:message key="save">Save</wicket:message></button></p>
</form>
</wicket:extend>
```

Install the converter, give it the folders of the sources, and have it write into the crate:

```sh
cargo install --git https://github.com/reiern70/bails bails-convert
cargo bails-convert templates ../helpdesk-wicket/src/main/java --out src
```

```text
Wrote 3 templates into src, 3 of them with nothing left to do.
```

`TicketsPage.html` is now `src/tickets.html`, and extends the layout its Java class did:

```html
<!-- src/base.html -->
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title><bails:message key="page-title">Help desk</bails:message></title>
</head>
<body>
<p><a bails:id="home">All tickets</a></p>
<bails:child/>
</body>
</html>
```

```html
<!-- src/tickets.html -->
<bails:extend layout="base.html">
<h1><bails:message key="page-title">Open tickets</bails:message></h1>
<ul bails:id="messages"></ul>
<table bails:id="list">
<tr bails:id="tickets">
<td><a bails:id="edit"><span bails:id="subject">The printer is on fire</span></a></td>
<td><a href="#" bails:id="close"><bails:message key="close">Close</bails:message></a></td>
</tr>
</table>
</bails:extend>
```

```html
<!-- src/ticket.html -->
<bails:extend layout="base.html">
<h1><bails:message key="page-title">A ticket</bails:message></h1>
<ul bails:id="messages"></ul>
<form bails:id="form">
<p><label bails:for="subject"><bails:label><bails:message key="form-subject"/></bails:label></label> <input bails:id="subject"></p>
<p><textarea bails:id="details" bails:message-placeholder="details-hint"></textarea></p>
<p><button bails:id="save"><bails:message key="save">Save</bails:message></button></p>
</form>
</bails:extend>
```

On a real application the command also lists what it leaves to you, one line each with the file, line and column. Most
often:

| It says | Do |
|---|---|
| `<wicket:link>` linked `OrdersPage.html` to its page | Write `bails:page="orders"`, the name the page is mounted by, or a plain URL while the page is still Wicket's |
| `<wicket:link>` resolved `logo.png` from the class's folder | Serve the file as an [asset](for-wicket-developers.md#header-contributions) and write its URL |
| A page of Bails runs no code in an attribute | Move the `onclick` into a script's file, or make it a component's [Ajax event](for-wicket-developers.md#ajax-links-behaviors-and-ajaxrequesttarget) |
| The Content-Security-Policy of Bails refuses a `style` | Make it a class of the style sheet |
| The id `user.name` is `user-name` in Bails | Nothing in the template: the field of the struct is `user_name` |
| `#[template]` refuses it: `</td>` closes `<span>` | Close the element: Wicket and browsers forgive one left open, Bails does not |
| `#[template]` refuses it: `<bails:child/>` cannot be inside an element with a `bails:id` | Take the id off when the element only groups. A form around what each page adds, or an element that is hidden or rendered again, goes with its component into each template that extends this one |
| What this `<wicket:panel>` holds is not shown | It is beside a `<wicket:extend>`, which alone Wicket shows: take it out, or put it in what extends |

The whole table of what becomes what is in [Templates](migrating-from-wicket.md#templates).

## 4. Convert the texts

The help desk's are two files:

```properties
# com/acme/helpdesk/TicketPage.properties
page.title=A ticket
form.subject=Subject
form.subject.Required=Say what it is about.
details.hint=What happened?
save=Save
saved=The ticket «${subject}» was saved.
```

```properties
# com/acme/helpdesk/TicketsPage.properties
page.title=Open tickets
close=Close
```

The same converter turns them into Fluent, given the same folders, so that it names each file after its template:

```sh
cargo bails-convert texts ../helpdesk-wicket/src/main/java --out texts
```

```text
Wrote 2 files of texts into texts, 2 of them with nothing left to do; 8 texts in all.
```

```ftl
# texts/en/ticket.ftl
page-title = A ticket
form-subject = Subject
form-subject-required = Say what it is about.
details-hint = What happened?
save = Save
saved = The ticket «{ $subject }» was saved.
```

```ftl
# texts/en/tickets.ftl
page-title = Open tickets
close = Close
```

- The keys are looked up from the component outwards, as in Wicket, so `form-subject-required` is the message of the
  field `subject` in the form `form`.
- The layout's `page.title` is each page's own: a page finds its texts first, then the layout's.
- Another language is another folder, `texts/es/ticket.ftl` for `TicketPage_es.properties`. The files that name no
  language are taken for English; `--language es` says another.
- The texts of the application class are `texts/en.ftl`.

It lists what it leaves to you as it does for the templates. Most often:

| It says | Do |
|---|---|
| `{0}` is `$arg0` | Name the argument for what it is, `$count`, in each language and in the code's `Args` |
| `${address.city}` is `$address-city` | Give the text an argument of that name in the code: Bails reads no property of a model |
| A `ChoiceFormat` is a selector in Fluent | Write the [selector](for-wicket-developers.md#texts-properties-and-fluent). Until then the text shows the format as it was |
| `{0,number,#.#}` is `$arg0` without its format | Write [`NUMBER` or `DATETIME`](for-wicket-developers.md#numbers-amounts-and-dates-in-the-locale) with its options |
| A text holds no markup in Bails | Put the tags in the template, with a text for each part |
| `a.b` is `a-b` in Bails, and so is `a-b` | Rename one of the two, in the template and the code too |
| Its class has no template | Move the texts to the templates that show them, or to the application's |

The whole table of what becomes what is in [Texts](migrating-from-wicket.md#texts).

## 5. Write the skeletons of the pages

The third command reads the Java classes too, and writes a file of Rust beside each template: the struct of
`#[template]`, the page with its parameters and its state, and a component for each id, of the type the Java class
creates. It reads the templates where step 3 wrote them, with what you changed in them since:

```sh
cargo bails-convert pages ../helpdesk-wicket/src/main/java --out src
```

```text
../helpdesk-wicket/src/main/java/com/acme/helpdesk/TicketPage.java:9:59: `add(StringValidator.maximumLength(80))`
Wrote 3 skeletons into src, with 7 todo!() to write in the place of the Java.
Declare their modules, in main.rs or lib.rs when that is the folder:
pub mod base;
pub mod ticket;
pub mod tickets;
```

This is the page of `src/ticket.rs`, whose Java class is in [step 9](#9-a-page-with-a-form):

```rust,ignore,generated
impl Page for TicketPage {
    type Params = TicketParams;
    type State = TicketState;

    async fn init(_params: TicketParams, _cx: &PageContext<'_>) -> Result<TicketState> {
        todo!("TicketPage.java:3: what the constructor of `TicketPage` does before the page is shown")
    }

    fn build(_state: &TicketState) -> Box<dyn Component<TicketState>> {
        Box::new(TicketView {
            layout: super::base::base_page(),
            messages: FeedbackPanel::new(),
            form: Form::new(ticket_view::Form {
                // TODO TicketPage.java:9: `add(StringValidator.maximumLength(80))`
                subject: TextField::new(lens!(TicketState => subject)).required(),
                details: TextArea::new(lens!(TicketState => details)),
                save: Button::new(|_: &mut TicketState, _: &mut EventContext<'_>| {
                    todo!("TicketPage.java:13: onSubmit of the Button `save`")
                }),
            }),
        })
    }
}
```

It compiles as it is. Each `todo!()` stands for logic, which is not converted: it names the line and the method of the
Java class to read, and it panics when it is reached, so nothing left to do is passed over in silence. To finish a page:

1. Declare the modules the command prints and run `cargo fmt`, then `cargo check`.
2. Write the state first: the fields it needs besides those of the form, and what `init` reads. A `DataPage` has
   its data to write too: the `todo!()` of its `load` names the components that show it.
3. Go through the `todo!()` and the `// TODO` of the file, with the Java class beside it. The next steps do so for the
   help desk; they write its three pages in one file, with shorter names.
4. When none is left, go through the [checklist](#checklist-for-each-page).

A coding agent can do the same work: give it the skeleton, the Java class and this page.

What the command cannot tell, it says, with the file, line and column, and never guesses:

| It says | Do |
|---|---|
| nothing creates `total`, with its id written as a string | Find where Java creates it: the id is in a constant, or a method of another class adds it |
| the `DataTable` `orders` has no skeleton | Write the component it names. Until then the id is a `Container` that panics when the page is shown |
| the `TextField` `price` holds a `BigDecimal`, and here a text | Give the field of the state its type |
| Wicket's `EmailTextField` checks its value: add the validator `Email` | Add it: the field has it there without the page saying so |
| the `CheckBox` `chosen` is a field of a row | Write its [lens](reusing-components.md), by the key of the row |
| `add(StringValidator.maximumLength(80))` | Add the [validator](forms.md) of Bails |
| the constructor of `BookPanel` takes `long book`, and where the panel is used: is given `id` | Give its function what it needs of it, as in [step 12](#12-a-whole-application-and-what-it-took) |
| renderHead of `MainPage` | See [Header contributions](for-wicket-developers.md#header-contributions) |
| no skeleton: it extends `Border`, which is neither a page nor a panel | Write it by hand, as in [Reusing components](reusing-components.md) |

- **Data**: a page is a `DataPage` when its class names a `LoadableDetachableModel` or a data provider, when it has a
  `DataTable` or a `DataView`, or when a label, a list, a choice, a link or a panel is given something of a service: a
  field with `@SpringBean` or `@Inject`, the application, the session, or a method or a variable that gets it from them.
  So is a page with a panel that does. A service it finds in another way, as in a static field, it does not see. What a
  layout shows of them is a note, as each page that extends it loads that.
- **Handles**: a component with `setOutputMarkupId(true)` carries a [`Handle`](../crates/bails/src/handle.rs), a constant
  of its file, for the handlers to add: `cx.add(&LIST)`. With `setOutputMarkupPlaceholderTag(true)` it has
  `with_placeholder()` too. A list, or the item of a row, is a note: give the handle to what the list is in.
- **Modules**: a file has the name of its template, but `books/BooksPage` is `books/books_page.rs`, as Clippy refuses a
  module with the name of the one it is in.
- **Rights** are never converted. Where the command sees one, the page or the component stays closed behind a `todo!()`
  that names each, until you have written who may:
  - An annotation that restricts, as `@AuthorizeInstantiation`, `@RolesAllowed`, `@Secured`, `@PreAuthorize`, `@DenyAll`
    or `@RequiresRoles`, makes the page's `access`. It is seen on the page, on the classes it extends, on their
    constructors and in the `package-info.java` of their packages. On a component's class it makes its `visible_when`.
  - `isVisible`, `onConfigure`, `setVisible`, `setVisibilityAllowed`, `remove`, and an `if`, `else`, `switch`, loop, `? :`
    or early `return` that a component is made or added under, make its `visible_when`. `isEnabled` and `setEnabled` make
    its `enabled_when`. When one of them asks the session or the roles, the `todo!()` says to write `.needs(…)` in its
    place: a closure gets the page's state, which does not know the user.
  - An annotation is known by its name, or by those it has itself. One that is not known is a note.
- **Rights it does not see** you have to look for yourself. It says only that they are there when a file names
  `MetaDataRoleAuthorizationStrategy`, `setAuthorizationStrategy` or another authorization strategy, when a Java file
  cannot be read, and when a page extends a class that is not in the folders. It says nothing of those in `web.xml`, in
  a filter or the configuration of Spring Security, in a request cycle listener, or in a service the page calls.
- A base class with `<wicket:child/>` and a panel each become a function that makes their components, for any page's
  state. A panel that extends another gets that one's as its `layout`: a `<wicket:panel>` around its `<wicket:extend>`
  goes. A base class with its `<wicket:child/>` inside an element with an id has no skeleton, and neither have those that
  extend it, until you change its template as step 3 says and run the command again.
- The command never writes over a file. If one of its files is there it writes none, so to write a skeleton anew, remove
  the old one or give another folder.

## 6. Bring the services

What Wicket's pages call through Spring or a static getter goes into the application as an extension, which pages and
handlers find with `cx.extension`. This one keeps the tickets in memory in the place of a database; with one, its
methods are `async`, as in the [tutorial](tutorial.md#4-the-contacts):

```rust
#[derive(Clone, Default, Serialize, Deserialize)]
struct Ticket {
    id: u64,
    subject: String,
    details: String,
}

/// The open tickets.
#[derive(Clone, Default)]
struct Tickets(Arc<Mutex<Vec<Ticket>>>);

impl Tickets {
    fn open(&self) -> Vec<Ticket> {
        self.0.lock().unwrap().clone()
    }

    fn save(&self, ticket: &Ticket) {
        let mut tickets = self.0.lock().unwrap();
        tickets.retain(|other| other.id != ticket.id);
        tickets.push(ticket.clone());
        tickets.sort_by_key(|ticket| ticket.id);
    }

    fn close(&self, id: u64) {
        self.0.lock().unwrap().retain(|ticket| ticket.id != id);
    }
}

fn tickets(found: Option<&Tickets>) -> Result<Tickets> {
    found
        .cloned()
        .ok_or_else(|| Error::new(ErrorKind::Internal, "the application has no tickets"))
}
```

## 7. The layout

```java
public abstract class BasePage extends WebPage {
    protected BasePage() {
        add(new BookmarkablePageLink<>("home", TicketsPage.class));
    }
}
```

A base class becomes a function that makes the layout's components. It works for the state `S` of any page, which calls
it to fill its field `layout`:

```rust,ignore
#[template("base.html")]
struct BaseView;

fn layout<S: Send + Sync + 'static>() -> BaseView<impl Component<S>> {
    BaseView {
        home: PageLink::to::<TicketsPage>(|_: &S| ()),
    }
}
```

A template without a `bails:id` makes no such field. For a base class with more in it, as protected methods a page
overrides, see [Reusing components](reusing-components.md).

## 8. A page that shows data

```java
public class TicketsPage extends BasePage {
    public TicketsPage() {
        add(new FeedbackPanel("messages"));
        WebMarkupContainer list = new WebMarkupContainer("list");
        list.setOutputMarkupId(true);
        add(list);
        list.add(new ListView<>("tickets", LoadableDetachableModel.of(() -> tickets.open())) {
            @Override
            protected void populateItem(ListItem<Ticket> item) {
                long id = item.getModelObject().getId();
                PageParameters parameters = new PageParameters().set("id", id);
                item.add(new BookmarkablePageLink<>("edit", TicketPage.class, parameters)
                    .add(new Label("subject", item.getModelObject().getSubject())));
                item.add(new AjaxLink<Void>("close") {
                    @Override
                    public void onClick(AjaxRequestTarget target) {
                        tickets.close(id);
                        target.add(list);
                    }
                });
            }
        });
    }
}
```

A `LoadableDetachableModel` says that the page shows what others change too: that is a `DataPage`, which loads its data
for each request and stores none of it. This page has nothing else to remember, so its state is `()`:

```rust,ignore
#[template("tickets.html")]
struct TicketsView;

struct TicketsPage;

/// What the components read: the state, with the tickets loaded for this request.
type Shown = Loaded<(), Vec<Ticket>>;

/// The part of the page the handlers render again.
const LIST: Handle = Handle::new();

impl DataPage for TicketsPage {
    type Params = ();
    type State = ();
    type Data = Vec<Ticket>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    async fn load(_state: &(), cx: &PageContext<'_>) -> Result<Vec<Ticket>> {
        Ok(tickets(cx.extension())?.open())
    }

    fn build(_page: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(TicketsView {
            layout: layout(),
            messages: FeedbackPanel::new(),
            list: Container::new(tickets_view::List {
                tickets: ListView::new(
                    |page: &Shown| page.data().iter().map(|ticket| ticket.id).collect::<Vec<_>>(),
                    |id: u64| tickets_view::list::Tickets {
                        edit: PageLink::to::<TicketPage>(move |_: &Shown| TicketParams { id }).with_children(
                            tickets_view::list::tickets::Edit {
                                subject: Label::new(move |page: &Shown| {
                                    let ticket = page.data().iter().find(|ticket| ticket.id == id);
                                    ticket.map(|ticket| ticket.subject.clone()).unwrap_or_default()
                                }),
                            },
                        ),
                        close: Link::new(move |_: &mut Shown, cx| match tickets(cx.extension()) {
                            Ok(tickets) => {
                                tickets.close(id);
                                cx.add(&LIST);
                            }
                            Err(error) => cx.fail(error),
                        }),
                    },
                ),
            })
            .handle(LIST),
        })
    }
}
```

| In the Java class | Here |
|---|---|
| The constructor's `add(…)`, one for each id | A field of the struct for each id. One forgotten does not compile, where Wicket fails as the page renders |
| Components added to another, `list.add(…)` | A struct of its own for what `list` holds, `tickets_view::List` |
| `LoadableDetachableModel` | `load` |
| `populateItem(ListItem<Ticket>)` | A closure that makes the components of a row from its key |
| `AjaxLink` with `onClick(target)` | `Link` with a closure; without JavaScript it works as a plain link, as an `AjaxFallbackLink` |
| `setOutputMarkupId(true)`, `target.add(list)` | A `Handle`, `cx.add(&LIST)` |

## 9. A page with a form

```java
public class TicketPage extends BasePage {
    public TicketPage(PageParameters parameters) {
        Ticket ticket = tickets.find(parameters.get("id").toLong());
        if (ticket == null) {
            throw new AbortWithHttpErrorCodeException(404);
        }
        add(new FeedbackPanel("messages"));
        Form<Ticket> form = new Form<>("form", new CompoundPropertyModel<>(ticket));
        form.add(new RequiredTextField<String>("subject").add(StringValidator.maximumLength(80)));
        form.add(new TextArea<String>("details"));
        form.add(new Button("save") {
            @Override
            public void onSubmit() {
                tickets.save(form.getModelObject());
                getSession().success(getString("saved", form.getModel()));
                setResponsePage(TicketsPage.class);
            }
        });
        add(form);
    }
}
```

Here the state is the ticket being edited, read once as the page opens, so it is a `Page`: `init` reads it, and `build`
makes the components.

```rust
#[template("ticket.html")]
struct TicketView;

#[derive(Serialize, Deserialize)]
struct TicketParams {
    id: u64,
}

struct TicketPage;

impl Page for TicketPage {
    type Params = TicketParams;
    type State = Ticket;

    async fn init(params: TicketParams, cx: &PageContext<'_>) -> Result<Ticket> {
        let open = tickets(cx.extension())?.open();
        open.into_iter()
            .find(|ticket| ticket.id == params.id)
            .ok_or_else(|| Error::new(ErrorKind::NotFound, "there is no such ticket"))
    }

    fn build(_ticket: &Ticket) -> Box<dyn Component<Ticket>> {
        Box::new(TicketView {
            layout: layout(),
            messages: FeedbackPanel::new(),
            form: Form::new(ticket_view::Form {
                subject: TextField::new(lens!(Ticket => subject))
                    .required()
                    .validator(Length::max(80)),
                details: TextArea::new(lens!(Ticket => details)),
                save: Button::new(|ticket: &mut Ticket, cx| {
                    if let Err(error) = save(ticket, cx) {
                        cx.fail(error);
                    }
                }),
            }),
        })
    }
}

fn save(ticket: &Ticket, cx: &mut EventContext<'_>) -> Result<()> {
    tickets(cx.extension())?.save(ticket);
    let saved = cx.text_with("saved", &Args::new().with("subject", ticket.subject.clone()))?;
    cx.message_on_next_page(Level::Success, saved);
    cx.redirect::<TicketsPage>(())
}
```

- `PageParameters` are a struct, `TicketParams`. A URL whose `id` is no number is answered with a
  400, bad request, with no code of the page's.
- A `CompoundPropertyModel` finds the property by the id; here each field names its place with a `lens!`, which the
  compiler checks.
- The order of a submit is Wicket's: required, convert, validate, and only then the values are written and the button's
  handler runs. When a field is refused the ticket stays as it was, and the page shows the messages and what was typed.
- `getSession().success(…)` with `setResponsePage` is `message_on_next_page` with `redirect`.

[Forms, validators and feedback](for-wicket-developers.md#forms-validators-and-feedback) has the other fields,
validators and converters.

## 10. The application class

`HelpDeskApplication.init()` becomes the function that builds the `App`, with each page at the URL it had, so bookmarks
and links from elsewhere stay right:

```rust
fn app(tickets: Tickets) -> App {
    let texts = Texts::builder()
        .dir("texts")
        .form_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts are read");
    App::builder()
        .mount::<TicketsPage>("/")
        .mount::<TicketPage>("/ticket/{id}")
        .extension(tickets)
        .texts(texts)
        .mode(Mode::Development)
        .build()
}
```

`form_texts` brings the messages of the validators, as `Length`'s. There is no servlet container nor `web.xml`: the
program is the server.

```rust,no_run
#[tokio::main]
async fn main() -> std::io::Result<()> {
    let tickets = Tickets::default();
    tickets.save(&Ticket {
        id: 1,
        subject: "The printer is on fire".to_owned(),
        details: String::new(),
    });
    let router = Router::new().bails(app(tickets));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
}
```

`cargo run`, and open <http://127.0.0.1:3000/>. For production, with `Mode::Production`, a secret and a store of states,
see [Hosting](hosting.md).

## 11. The tests

The `WicketTester` tests of a page say what it has to go on doing, so convert them with it, or write them first if there
are none. A path of ids is the same but for a `ListView`, whose rows are named by their key and not by their index:

```rust
use bails_test::Tester;

fn tester() -> Tester {
    let tickets = Tickets::default();
    for (id, subject) in [(1, "The printer is on fire"), (2, "No coffee")] {
        tickets.save(&Ticket {
            id,
            subject: subject.to_owned(),
            details: String::new(),
        });
    }
    Tester::new(app(tickets))
}

#[tokio::test]
async fn a_ticket_is_closed() {
    let mut tester = tester();
    tester.start::<TicketsPage>(()).await;

    tester.click("list:tickets:1:close").await;

    tester
        .assert_updated("list")
        .assert_not_contains("The printer is on fire")
        .assert_text("list:tickets:2:edit:subject", "No coffee");
}

#[tokio::test]
async fn a_ticket_is_edited() {
    let mut tester = tester();
    tester.start::<TicketPage>(TicketParams { id: 2 }).await;

    tester.form("form").fill("subject", "").submit_with("save").await;
    tester
        .assert_page::<TicketPage>()
        .assert_feedback("messages", &["Say what it is about."]);

    tester.form("form").fill("subject", "Cold coffee").submit_with("save").await;
    tester
        .assert_page::<TicketsPage>()
        .assert_feedback("messages", &["The ticket «Cold coffee» was saved."])
        .assert_text("list:tickets:2:edit:subject", "Cold coffee");
}

#[tokio::test]
async fn a_url_of_no_ticket_is_refused() {
    let mut tester = tester();
    tester.start::<TicketPage>(TicketParams { id: 7 }).await;
    tester.assert_status(axum::http::StatusCode::NOT_FOUND);

    tester.get("/ticket/printer").await;
    tester.assert_status(axum::http::StatusCode::BAD_REQUEST);
}
```

| `WicketTester` | `Tester` |
|---|---|
| `startPage(TicketPage.class, parameters)` | `start::<TicketPage>(params).await` |
| `clickLink("list:tickets:0:close")` | `click("list:tickets:1:close").await` |
| `newFormTester("form")`, `setValue`, `submit("save")` | `form("form").fill(…).submit_with("save").await` |
| `assertRenderedPage`, `assertLabel` | `assert_page`, `assert_text` |
| `assertErrorMessages`, `assertFeedback` | `assert_feedback` |
| `assertComponentOnAjaxResponse` | `assert_updated` |

## 12. A whole application, and what it took

[`examples/moved`](../examples/moved/) has a small library's application whole: the Wicket one, what the converters wrote
of it, and the Bails one, whose tests say the same as the `WicketTester` ones. It has seven pages, two panels and a
layout, with a sortable table, a form with every kind of field, texts in two languages and a page for one role.

When it was moved, in December 2026, the work was:

| | The converters wrote | By hand |
|---|---|---|
| Templates | 10 files, 142 lines | 3 lines, which ask for the style sheet |
| Texts | 20 files, 128 texts in two languages | 1 name of an argument, in both languages |
| Pages and panels | 10 skeletons, 454 lines with 40 `todo!()` | 334 lines written, 231 removed |
| Services, session and rights, application, `main` | | 377 lines in 6 files, for 11 classes of Java |

So the templates and the texts are done when the converters are, and the work is in the pages. The skeletons have got
closer since: they are a `DataPage` where one is needed, have the handles, and say where an argument or a `.needs(…)` is
missing. What was left to know, in the order it came up:

| In Wicket | In Bails |
|---|---|
| The page shows a panel or a `DataTable` that reads a service, or a `Label` whose model does | It is a `DataPage`: what the panel shows is loaded in the page's `load`, whose `todo!()` names each component that shows it |
| A panel's constructor takes an argument | So does its function. For what it shows, let it take where that is in the page: `recommend_panel(shown: fn(&S) -> &Recommended)` |
| A component of the layout is visible by the user or their roles | [`.needs(…)`](signing-in.md#who-may-see-what) in the place of the `visible_when`: a layout's closures get the page's state, which knows no session |
| `setOutputMarkupId(true)` and `target.add(book)` | The `Handle` that the skeleton has for `book`, `cx.add(&BOOK)`. That of the layout's feedback panel is in the layout's module, for every page to add |
| `renderHead` with the CSS of the class | Copy the file, and ask for it in the template: `<bails:head><link rel="stylesheet" bails:asset="library.css"></bails:head>` |
| A style sheet with `.feedbackPanelERROR`, `.feedbackPanelSUCCESS` and the `.error` of a label | `.bails-feedback-error`, `.bails-feedback-success`, and `.bails-invalid`, which is of the field and not of its label |
| `EnumChoiceRenderer` | [`choice_texts!`](../crates/bails/src/form/text_choices.rs), with the keys the converter made: `static BRANCHES: "Branch" = Branch { Centre => "CENTRE", … }` for `Branch.CENTRE` |
| `DropDownChoice` whose value starts as `null` | `DropDownChoice::optional`, on an `Option<Branch>` |
| `LocalDateTextField` on an `<input type="date">` | `TextField` on an `Option<NaiveDate>`; no pattern |
| The texts of the `DataTable`, as `NavigatorLabel` | `.table_texts(&["en", "es"])` beside `form_texts`, each with every language |
| `invalidate()` and `continueToOriginalDestination()` | `cx.end_session()` and `cx.continue_to_destination()`, with `cx.renew_session()` at the sign-in: [Signing in](signing-in.md) |
| `clickLink("table:topToolbars:toolbars:1:span:navigator:next")` | `click("table:top:navigation:next")`; a header is `table:top:headers:year`, by its column, and a cell `table:rows:1:title`, by the row's key and the column |

A test's path has the id as the template writes it, `signOut`, and not the struct's field, `sign_out`. And a page moved
this way does more than it did without JavaScript, where an `AjaxLink` and an `AjaxButton` do nothing.

## Checklist for each page

1. Its template is converted, and every line the converter wrote about it is dealt with.
2. Its texts are converted to `texts/<language>/`, in each language the application has, and every line about them is
   dealt with.
3. `Params` holds what it read from `PageParameters`, and it is mounted at the same URL.
4. It is a `DataPage` if it showed a `LoadableDetachableModel` or what a service gives, else a `Page`. Its `State` holds
   only what the user is doing: no service, and no data that others change.
5. Each `onClick`, `onSubmit` and behavior is a closure or a handler, and what each added to the `AjaxRequestTarget` is a
   `cx.add`.
6. Its `isVisible` and `isEnabled` are `visible_when` and `enabled_when`, and its
   [authorization](for-wicket-developers.md#authorization-iauthorizationstrategy-wicket-auth-roles-and-the-sign-in-page)
   is there: an annotation of the Java class is easy to miss.
7. Its tests pass, those of its rights too.
8. It was looked at beside Wicket's, with JavaScript and without.

Then [send its path to Bails](migrating-from-wicket.md#moving-a-page), and take the next.
