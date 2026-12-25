# Tutorial: from a first page to a small CRUD application

This tutorial builds two things with Bails: a page that greets, to see how a page, its template and its state fit
together, and then an address book, whose contacts are listed, searched, created, edited and deleted in a SQLite
database. It takes no JavaScript of your own.

You need Rust 1.94 or later, which `sqlx` asks for (Bails itself takes 1.88), and to know Rust a little: structs,
traits, closures and `async`. You need not know Apache Wicket; if you do, [Bails for Wicket
developers](for-wicket-developers.md) maps its ideas to these.

CI compiles the code of this page, block after block, and runs its tests (`examples/guide`).

## 1. A first page

Make a project and add what it uses:

```sh
cargo new contacts
cd contacts
cargo add bails bails-axum axum
cargo add serde --features derive
cargo add tokio --features macros,net,rt-multi-thread
cargo add sqlx@0.9 --features runtime-tokio,sqlite,derive
cargo add --dev bails-test
```

A page has a template, plain HTML in which a `bails:id` marks each element the code fills. Put this one next to
`main.rs`:

```html
<!-- src/hello.html -->
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Hello from Bails</title>
</head>
<body>
<h1 bails:id="greeting">Hello, world!</h1>
<p><a href="#" bails:id="more">Once more</a>, up to ten times.</p>
</body>
</html>
```

The rest goes in `src/main.rs`, in place of what `cargo new` wrote. These are the imports of the whole tutorial; the
compiler warns of those not used yet:

```rust
use std::net::SocketAddr;

use axum::Router;
use bails::form::{FormTextsExt, Length, Level, ValidationError};
use bails::{
    App, BoxFuture, Button, Component, ComponentExt, Container, DataPage, Error, ErrorKind, EventContext,
    FeedbackPanel, Form, Handle, InState, Label, Link, ListView, Loaded, Mode, Page, PageContext, PageLink, Result,
    TextField, Texts, lens, template,
};
use bails_axum::RouterExt;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use sqlx::sqlite::SqlitePoolOptions;
```

`#[template]` reads the template when the crate compiles, and turns the struct under it into one with a field for each
`bails:id`:

```rust
#[template("hello.html")]
struct HelloView;
```

The page is a type that implements `Page`. It says three things: the parameters its URL takes, the state it keeps
between requests, and the components that fill the template.

```rust
/// The parameters of `/hello/{name}`.
#[derive(Serialize, Deserialize)]
struct HelloParams {
    name: String,
}

/// What the page keeps between requests.
#[derive(Serialize, Deserialize)]
struct Greeting {
    name: String,
    times: usize,
}

struct HelloPage;

impl Page for HelloPage {
    type Params = HelloParams;
    type State = Greeting;

    async fn init(params: HelloParams, _cx: &PageContext<'_>) -> Result<Greeting> {
        Ok(Greeting {
            name: params.name,
            times: 1,
        })
    }

    fn build(_greeting: &Greeting) -> Box<dyn Component<Greeting>> {
        let hello = Handle::new();
        Box::new(HelloView {
            greeting: Label::new(|greeting: &Greeting| format!("Hello, {}! ", greeting.name).repeat(greeting.times))
                .handle(hello),
            more: Link::new(move |greeting: &mut Greeting, cx| {
                greeting.times = (greeting.times + 1).min(10);
                cx.add(&hello);
            }),
        })
    }
}
```

`main` mounts the page at a URL and serves the application with Axum:

```rust,no_run
#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = App::builder()
        .mount::<HelloPage>("/hello/{name}")
        .mode(Mode::Development)
        .build();
    let router = Router::new().bails(app);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
}
```

The development mode answers only machines near the server, which is what it needs the peer's address for. Run it with
`cargo run` and open <http://127.0.0.1:3000/hello/Ana>.

Try two mistakes. Take the field `more` out of `HelloView { … }`, or change `bails:id="more"` in the template to
`bails:id="again"`: neither compiles. The code and the template cannot drift apart.

## 2. What happens on a click

Click «Once more». The greeting grows, and the page does not load again. This is what happened:

1. On the first visit, `init` made the state from the URL's parameters, `build` made the components, and they rendered
   the template. Bails stored the state, and dropped the components.
2. The click sent an event by Ajax: Bails' own small script, which every page loads, does that. Bails read the state,
   built the components again and ran the link's closure, which changed the state.
3. `cx.add(&hello)` named the component to render again. A `Handle` is a name the code gives a component, so that it is
   found wherever it is in the page. The answer held that one `<h1>`, and the script put it in the place of the old.

`cx.add` takes a handle and nothing else, so a name you did not declare does not compile. For a part that another
component makes inside itself, such as the table of a `Crud`, name the component by its handle and the part by where it
is inside: `cx.add_inside(&USERS, "table")`. `cx.add_page()` renders the whole page. A component also has a path, its
`bails:id`s from the page's root joined by `:`, and `cx.add_path` takes that, for the few places that have nothing else:
[which component a handler names](updates.md#which-component-a-handler-names) says when.

So a component is never a place to keep something: what must last is in the state, a plain `serde` struct. A closure
such as the label's reads the state each time the component renders.

Switch JavaScript off in the browser and click again: the same link works, and loads the page whole.

## 3. A test

The tester drives the application in memory, as a browser would, without a server. Add this line to `main.rs`:

```rust
#[cfg(test)]
mod tests;
```

and write `src/tests.rs`. The tester finds a component by its path, the `bails:id`s that lead to it, or by its
handle, `tester.click(&MORE)`, when that is a constant the test can name:

```rust
use bails_test::Tester;

use super::*;

#[tokio::test]
async fn the_link_greets_once_more() {
    let app = App::builder()
        .mount::<HelloPage>("/hello/{name}")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);

    tester.get("/hello/Ana").await;
    tester.assert_text("greeting", "Hello, Ana!");

    tester.click("more").await;
    tester
        .assert_updated("greeting")
        .assert_text("greeting", "Hello, Ana! Hello, Ana!");
}
```

`cargo test` runs it.

## 4. The contacts

Now the address book. Its records are a table of SQLite, behind a type of the application's own. Nothing here is
Bails': it is `sqlx`, and could be any database.

```rust
#[derive(Clone, Default, Serialize, Deserialize, sqlx::FromRow)]
struct Contact {
    /// The key the database gave it, `0` for one not saved yet.
    id: i64,
    name: String,
    email: String,
}

#[derive(Clone)]
struct Contacts(SqlitePool);

impl Contacts {
    async fn open(url: &str) -> sqlx::Result<Self> {
        // One connection, as each to `sqlite::memory:` would open a database of its own.
        let pool = SqlitePoolOptions::new().max_connections(1).connect(url).await?;
        sqlx::query("CREATE TABLE IF NOT EXISTS contact (id INTEGER PRIMARY KEY, name TEXT NOT NULL, email TEXT NOT NULL)")
            .execute(&pool)
            .await?;
        Ok(Self(pool))
    }

    /// The contacts whose name or email holds `text`, all of them when it is empty.
    async fn search(&self, text: &str) -> sqlx::Result<Vec<Contact>> {
        sqlx::query_as(
            "SELECT id, name, email FROM contact
             WHERE instr(lower(name), lower(?1)) OR instr(lower(email), lower(?1)) OR ?1 = ''
             ORDER BY name, id LIMIT 100",
        )
        .bind(text)
        .fetch_all(&self.0)
        .await
    }

    async fn find(&self, id: i64) -> sqlx::Result<Option<Contact>> {
        sqlx::query_as("SELECT id, name, email FROM contact WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.0)
            .await
    }

    /// Inserts a new contact, or updates it; `false` when it is no longer there to update.
    async fn save(&self, contact: &Contact) -> sqlx::Result<bool> {
        let query = if contact.id == 0 {
            sqlx::query("INSERT INTO contact (name, email) VALUES (?, ?)")
        } else {
            sqlx::query("UPDATE contact SET name = ?, email = ? WHERE id = ?")
        };
        let mut query = query.bind(&contact.name).bind(&contact.email);
        if contact.id != 0 {
            query = query.bind(contact.id);
        }
        Ok(query.execute(&self.0).await?.rows_affected() == 1)
    }

    async fn delete(&self, id: i64) -> sqlx::Result<()> {
        sqlx::query("DELETE FROM contact WHERE id = ?").bind(id).execute(&self.0).await?;
        Ok(())
    }
}
```

The application will put a `Contacts` into each request, where pages and handlers find it with `cx.extension`. Two
functions turn what may go wrong into errors of Bails, which it answers with an error page and reports through
`tracing`:

```rust
fn contacts(found: Option<&Contacts>) -> Result<Contacts> {
    found
        .cloned()
        .ok_or_else(|| Error::new(ErrorKind::Internal, "the application has no contacts"))
}

fn database(error: sqlx::Error) -> Error {
    Error::internal("the database failed", error)
}
```

## 5. The list

Both pages of the address book share what is around them, so it goes in a layout, a template with a `<bails:child/>`
where the page's own goes:

```html
<!-- src/layout.html -->
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<bails:head><title>Contacts</title></bails:head>
</head>
<body>
<bails:child/>
</body>
</html>
```

The page extends it. The element `rows` is written once here and rendered once for each contact:

```html
<!-- src/contacts.html -->
<bails:extend layout="layout.html">
<h1>Contacts</h1>
<ul bails:id="messages"></ul>
<p><label>Search <input type="search" bails:id="search"></label> <a bails:id="new">New contact</a></p>
<div bails:id="list">
<p bails:id="none">No contact was found.</p>
<table>
<tr bails:id="rows">
<td><a bails:id="name"><span bails:id="text">Ana</span></a></td>
<td bails:id="email">ana@example.com</td>
<td><a href="#" bails:id="delete">Delete</a>
<span bails:id="confirm">Delete it? <a href="#" bails:id="yes">Yes</a> <a href="#" bails:id="no">No</a></span></td>
</tr>
</table>
</div>
</bails:extend>
```

This page shows data that is not its own: other users change it too. So it is a `DataPage`, which loads its data for
each request and never stores it. The state keeps only what the user is doing, the text they search and the contact they
are asked about. Its links go to `EditPage`, so it compiles once section 6 has added that page:

```rust,ignore
#[template("contacts.html")]
struct ContactsView;

#[derive(Default, Serialize, Deserialize)]
struct Browsing {
    search: String,
    deleting: Option<i64>,
}

/// What the page's components read: the state, with the contacts loaded for this request.
type Shown = Loaded<Browsing, Vec<Contact>>;

struct ContactsPage;

impl DataPage for ContactsPage {
    type Params = ();
    type State = Browsing;
    type Data = Vec<Contact>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Browsing> {
        Ok(Browsing::default())
    }

    async fn load(browsing: &Browsing, cx: &PageContext<'_>) -> Result<Vec<Contact>> {
        contacts(cx.extension())?.search(&browsing.search).await.map_err(database)
    }

    fn build(_page: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(ContactsView {
            messages: FeedbackPanel::new(),
            search: TextField::new(InState(lens!(Browsing => search))).on_change(|_: &mut Shown, cx| cx.add(&LIST)),
            new: PageLink::to::<EditPage>(|_: &Shown| EditParams { id: None }),
            list: Container::new(contacts_view::List {
                none: Container::empty().visible_when(|page: &Shown| page.data().is_empty()),
                rows: ListView::new(
                    |page: &Shown| page.data().iter().map(|contact| contact.id).collect::<Vec<_>>(),
                    |id: i64| contacts_view::list::Rows {
                        name: PageLink::to::<EditPage>(move |_: &Shown| EditParams { id: Some(id) }).with_children(
                            contacts_view::list::rows::Name {
                                text: Label::new(move |page: &Shown| shown(page, id).name),
                            },
                        ),
                        email: Label::new(move |page: &Shown| shown(page, id).email),
                        delete: Link::new(move |page: &mut Shown, cx| {
                            page.deleting = Some(id);
                            cx.add(&LIST);
                        })
                        .visible_when(move |page: &Shown| page.deleting != Some(id)),
                        confirm: Container::new(contacts_view::list::rows::Confirm {
                            yes: Link::new_async(delete),
                            no: Link::new(|page: &mut Shown, cx| {
                                page.deleting = None;
                                cx.add(&LIST);
                            }),
                        })
                        .visible_when(move |page: &Shown| page.deleting == Some(id)),
                    },
                ),
            })
            .handle(LIST),
        })
    }
}

/// The part of the page that shows the contacts, which the handlers render again.
const LIST: Handle = Handle::new();

/// The contact `id` of those loaded.
fn shown(page: &Shown, id: i64) -> Contact {
    page.data().iter().find(|contact| contact.id == id).cloned().unwrap_or_default()
}

/// Deletes the contact the user was asked about.
fn delete<'a>(page: &'a mut Shown, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
    Box::pin(async move {
        let Some(id) = page.deleting.take() else { return };
        match contacts(cx.extension()) {
            Ok(contacts) => match contacts.delete(id).await {
                Ok(()) => cx.add(&LIST),
                Err(error) => cx.fail(database(error)),
            },
            Err(error) => cx.fail(error),
        }
    })
}
```

- `lens!(Browsing => search)` names a place in the state, which the compiler checks. The field reads it to render, and
  writes what the user typed into it. `InState` says that it is in the page's state, not in its data.
- `on_change` sends the field as the user types, once they pause. The handler has only the list rendered again; `load`
  runs before that, with the new text.

- The list view gives each row the key of its contact, and the closure makes the row's components from it. An element
  with `bails:id`s inside it, as `confirm`, has a struct of its own, in a module named after the one around it.
- «Delete» only asks: it writes the key into the state, and `visible_when` shows the question in that row alone. «Yes»
  takes the key from the state, so the browser cannot name another. An event sent to a component that is not visible is
  refused.
- `delete` waits for the database, so it is a handler that gives a future, for `Link::new_async`. `cx.fail` answers
  with the error instead of an update.

## 6. The form

A link with a contact's key, or none for a new one, leads to the page that edits it:

```html
<!-- src/edit.html -->
<bails:extend layout="layout.html">
<bails:head><title>A contact</title></bails:head>
<h1 bails:id="title">New contact</h1>
<ul bails:id="messages"></ul>
<form bails:id="form">
<p><label>Name <input type="text" bails:id="name"></label></p>
<p><label>Email <input type="email" bails:id="email"></label></p>
<p><button bails:id="save">Save</button> <a bails:id="cancel">Cancel</a></p>
</form>
</bails:extend>
```

```rust,ignore
#[template("edit.html")]
struct EditView;

/// The parameters of `/contact?id=7`; without `id`, a new contact.
#[derive(Serialize, Deserialize)]
struct EditParams {
    id: Option<i64>,
}

struct EditPage;

impl Page for EditPage {
    type Params = EditParams;
    type State = Contact;

    async fn init(params: EditParams, cx: &PageContext<'_>) -> Result<Contact> {
        let Some(id) = params.id else {
            return Ok(Contact::default());
        };
        contacts(cx.extension())?
            .find(id)
            .await
            .map_err(database)?
            .ok_or_else(|| Error::new(ErrorKind::NotFound, "there is no such contact"))
    }

    fn build(_contact: &Contact) -> Box<dyn Component<Contact>> {
        Box::new(EditView {
            title: Label::new(|contact: &Contact| match contact.id {
                0 => "New contact",
                _ => "Edit contact",
            }),
            messages: FeedbackPanel::new(),
            form: Form::new(edit_view::Form {
                name: TextField::new(lens!(Contact => name))
                    .required()
                    .validator(Length::max(80))
                    .label(|_: &Contact| "Name"),
                email: TextField::new(lens!(Contact => email))
                    .required()
                    .validator(|email: &String| {
                        if email.contains('@') {
                            Ok(())
                        } else {
                            Err(ValidationError::text("Write an email address, with an @."))
                        }
                    })
                    .label(|_: &Contact| "Email"),
                save: Button::new_async(save),
                cancel: PageLink::to::<ContactsPage>(|_: &Contact| ()),
            }),
        })
    }
}
```

The function `save` comes below. Here the state is the contact being edited, read once from the database, so what the
user typed is kept from one request to the next. The form converts and checks every field first. When one is refused, nothing is written into the
state, the button's handler does not run, and the page shows the messages with the input as it was typed. When all are
taken, the lenses write them, and the handler saves:

```rust
fn save<'a>(contact: &'a mut Contact, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
    Box::pin(async move {
        if let Err(error) = store(contact, cx).await {
            cx.fail(error);
        }
    })
}

/// Saves the contact and goes back to the list, which says so.
async fn store(contact: &Contact, cx: &mut EventContext<'_>) -> Result<()> {
    if contacts(cx.extension())?.save(contact).await.map_err(database)? {
        cx.message_on_next_page(Level::Success, format!("{} was saved.", contact.name));
    } else {
        cx.message_on_next_page(Level::Warning, format!("{} was deleted meanwhile.", contact.name));
    }
    cx.redirect::<ContactsPage>(())
}
```

`cx.redirect` names the page by its type, so a change of its URL breaks no link. The session keeps the message until the
next page with a `FeedbackPanel` shows it, once.

## 7. The application

It mounts the pages, holds the contacts, and has the texts of the form's own messages, «Name is required.», which Bails
brings in four languages:

```rust
fn app(contacts: Contacts) -> App {
    let texts = Texts::builder()
        .form_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<ContactsPage>("/")
        .mount::<EditPage>("/contact")
        .mount::<HelloPage>("/hello/{name}")
        .extension(contacts)
        .texts(texts)
        .mode(Mode::Development)
        .build()
}
```

This `main` takes the place of the first:

```rust,no_run
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let contacts = Contacts::open("sqlite:contacts.db?mode=rwc").await?;
    let router = Router::new().bails(app(contacts));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await?;
    Ok(())
}
```

`cargo run`, open <http://127.0.0.1:3000/>, and add a contact. Leave its name empty once.

## 8. Its tests

Add them to `src/tests.rs`. Each has a database of its own, in memory:

```rust
async fn tester() -> Tester {
    let contacts = Contacts::open("sqlite::memory:").await.unwrap();
    for (name, email) in [("Ana", "ana@example.com"), ("Bruno", "bruno@example.com")] {
        let contact = Contact {
            id: 0,
            name: name.into(),
            email: email.into(),
        };
        contacts.save(&contact).await.unwrap();
    }
    let mut tester = Tester::new(app(contacts));
    tester.start::<ContactsPage>(()).await;
    tester
}

#[tokio::test]
async fn a_contact_is_added() {
    let mut tester = tester().await;
    tester.start::<EditPage>(EditParams { id: None }).await;

    tester.form("form").fill("email", "chen").submit_with("save").await;
    tester
        .assert_page::<EditPage>()
        .assert_feedback("messages", &["Name is required.", "Write an email address, with an @."]);

    tester
        .form("form")
        .fill("name", "Chen")
        .fill("email", "chen@example.com")
        .submit_with("save")
        .await;
    tester
        .assert_page::<ContactsPage>()
        .assert_feedback("messages", &["Chen was saved."])
        .assert_text("list:rows:3:email", "chen@example.com");
}

#[tokio::test]
async fn a_contact_is_edited() {
    let mut tester = tester().await;
    tester.start::<EditPage>(EditParams { id: Some(1) }).await;

    tester
        .form("form")
        .fill("email", "ana@example.org")
        .submit_with("save")
        .await;

    tester
        .assert_page::<ContactsPage>()
        .assert_text("list:rows:1:email", "ana@example.org");
}

#[tokio::test]
async fn a_contact_is_deleted_once_the_user_says_yes() {
    let mut tester = tester().await;

    tester.click("list:rows:2:delete").await;
    tester
        .assert_visible("list:rows:2:confirm")
        .assert_invisible("list:rows:1:confirm");

    tester.click("list:rows:2:confirm:yes").await;
    tester.assert_text("list:rows:1:name", "Ana").assert_not_contains("Bruno");
}

#[tokio::test]
async fn the_search_shows_the_contacts_that_match() {
    let mut tester = tester().await;

    tester.fire_with("search", "input", &[("search", "BRU")]).await;

    tester
        .assert_text("list:rows:2:name", "Bruno")
        .assert_not_contains("ana@example.com");
}
```

## Where to go next

- **What this leaves out.** When two users edit a contact at once, the last to save wins; the list shows the first
  hundred contacts and has no pages; and anyone may open it.
- **[Forms and validation](forms.md)** and **[Sessions and signing in](signing-in.md)** go on from this application.
- **[The CRUD panel](crud.md)** of `antilia-widgets` is this whole screen as one component, with a table that sorts and
  pages, dialogs, and a check that nobody else saved the record meanwhile. To get the application of a database you
  already have, see [Crudifier](../crates/bails-crudifier/README.md).
- **[Reusing components](reusing-components.md)**, once the same piece is in two pages, and **[Layouts](layouts.md)**, for
  layouts with components of their own.
- **[Deploying a first application](deploying.md)**, and then [hosting it on several servers](hosting.md), with rolling
  deploys.
- **The [examples](../examples/)** have texts in four languages, uploads and server push, each with its tests.
