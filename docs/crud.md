# The CRUD panel

The screen a Wicket developer builds first lists the records of one type, searches, sorts and pages them, creates and
edits one in a dialog, and deletes one after a question. In `antilia-widgets` that screen is one component,
[`Crud`](../crates/antilia-widgets/src/crud/mod.rs) (#155), drawn with the widgets of
[Advanced Widgets](https://github.com/reiern70/advanced-widgets): its data table, its dialogs, its notifications and,
in the application's own form, its inputs. The showcase's CRUD demo, [`examples/showcase/src/crud.rs`](../examples/showcase/src/crud.rs), shows it on the products of a shop, in a
table of SQLite:

```sh
cargo run --example showcase
```

Then open <http://127.0.0.1:3000/crud>.

This page builds a smaller one: the record, its table, the page, the form, and what the panel guards. It uses `bails`,
`antilia-widgets`, `bails-sqlx` with `sqlite`, `sqlx`, `chrono`, `serde` with `derive`, and
`rust_decimal` with `serde-with-str`. CI compiles the code of this page, block after block, and runs its test
(`examples/guide`).

## The record and its table

A record is a `serde` struct with a key ([`Keyed`](../crates/bails/src/model.rs)) and a `Default`, which the dialog
«New» starts from:

```rust
use std::fmt;

use antilia_widgets::crud::{Changed, Columns, Crud, CrudState};
use antilia_widgets::table::{Column, TableData};
use antilia_widgets::{DatePicker, Dropdown, Notifications, WidgetTextsExt, WidgetsExt, fields};
use bails::data::{Filters, Identifiable, InRequest};
use bails::form::{FormTextsExt, Range, ValidationError};
use bails::{
    App, Component, ComponentExt, Container, DataPage, Error, InState, Label, Loaded, Mode, PageContext, Result,
    TextField, Texts, lens, template,
};
use bails_sqlx::records::{Condition, SqlCrud, Table, TableRecord, Values};
use bails_sqlx::{SqlResultExt, Sqlite};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqlitePool, SqliteRow};
use sqlx::{FromRow, Row};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Category {
    Books,
    Garden,
    Kitchen,
    Toys,
}

impl Category {
    pub const ALL: [Category; 4] = [Category::Books, Category::Garden, Category::Kitchen, Category::Toys];

    /// Its name, as the table keeps it and the page shows it.
    pub fn name(&self) -> &'static str {
        match self {
            Category::Books => "Books",
            Category::Garden => "Garden",
            Category::Kitchen => "Kitchen",
            Category::Toys => "Toys",
        }
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Product {
    pub id: i64,
    pub name: String,
    #[serde(with = "rust_decimal::serde::str_option")]
    pub price: Option<Decimal>,
    pub category: Option<Category>,
    pub added: Option<NaiveDate>,
}

impl Identifiable for Product {
    type Id = i64;

    fn id(&self) -> Option<i64> {
        (self.id != 0).then_some(self.id)
    }
}
```

The fields the form edits are optional, so the dialog «New» starts empty, and the form requires each.

The panel reads and writes the records through [`CrudProvider`](../crates/bails/src/data/crud.rs): a
[`DataProvider`](../crates/bails/src/data/mod.rs) (`count`, `rows`, `row`) that also gives a record with the version it
is at (`find`), saves one (`save`: inserts it when it has no id, updates it otherwise) and deletes one, the last two at
the version it was read at. Its records are `Identifiable`: an id, `None` until the first save. Bails has two:
[`MemoryCrud`](../crates/bails/src/data/memory.rs), in memory, for tests; and `bails-sqlx`'s
[`SqlCrud`](../crates/bails-sqlx/src/records.rs), one table of SQLite or PostgreSQL. The application describes its
table once:

```rust
pub type Products = SqlCrud<Sqlite, Product>;

pub fn products(pool: SqlitePool) -> Products {
    let table = Table::new("product")
        .columns(["name", "price_cents", "category", "added"])
        .searched(["name", "category"])
        .sort("name", "name")
        .sort("price", "price_cents")
        .sort("category", "category")
        .sort("added", "added");
    SqlCrud::new(pool, table)
}
```

The record reads itself from a row with `sqlx`'s `FromRow`, and binds the columns the table writes, in their order,
with `TableRecord::bind`:

```rust
impl FromRow<'_, SqliteRow> for Product {
    fn from_row(row: &SqliteRow) -> sqlx::Result<Self> {
        let category: String = row.try_get("category")?;
        let added: String = row.try_get("added")?;
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            price: Some(Decimal::new(row.try_get("price_cents")?, 2)),
            category: Category::ALL.into_iter().find(|known| known.name() == category),
            added: added.parse().ok(),
        })
    }
}

/// `price` in cents, as the table keeps it.
fn cents(price: Decimal) -> Option<i64> {
    i64::try_from((price * Decimal::ONE_HUNDRED).round()).ok()
}

impl TableRecord<sqlx::Sqlite> for Product {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Sqlite>) {
        values
            .add(self.name.as_str())
            .add(self.price.and_then(cents))
            .add(self.category.map(|category| category.name()))
            .add(self.added.map(|added| added.to_string()));
    }
}

pub const SCHEMA: &str = "CREATE TABLE product (
    id INTEGER PRIMARY KEY,
    version BIGINT NOT NULL,
    name TEXT NOT NULL,
    price_cents BIGINT NOT NULL,
    category TEXT NOT NULL,
    added TEXT NOT NULL
)";
```

The table has a key column, `id`, which the database gives, and a version column, `version`,
which `SqlCrud` keep: an update or a delete names the version it read, and changes nothing when the row has another
one since. The price is kept in cents, `price_cents`, so that it sorts as a number; the sort key the page's column
names, `price`, orders by that column.

Every name in a `Table` is a `&'static str` of the code, checked to be letters, digits and underscores; every value,
the search's text among them, is bound as a parameter. No statement is built from what a user typed. A table whose
users see only some of its rows, such as a tenant's, has a scope: `SqlCrud::scope("tenant", |cx| …)` keeps every
statement to the rows whose column holds the request's value, and an insert writes it.
`SqlCrud::scope_where` takes a condition with bound values instead, or none for some requests, as the groups a user
moderates, and every group for an administrator:

```rust
/// The user who signed in, whom a layer of the application puts into the request's extensions.
#[derive(Clone)]
pub struct User {
    pub id: i64,
    pub is_admin: bool,
}

pub fn moderated<Group>(groups: SqlCrud<Sqlite, Group>) -> SqlCrud<Sqlite, Group> {
    groups.scope_where(|cx| {
        let user = cx
            .extension::<User>()
            .ok_or_else(|| Error::forbidden("nobody is signed in"))?;
        Ok((!user.is_admin).then(|| {
            Condition::new("id IN (SELECT group_id FROM group_user WHERE user_id = ? AND is_moderator)").bind(user.id)
        }))
    })
}
```

The search looks in the columns `searched` names, and in those of the row a reference points at when its join does, as
`Join::new("user_id", "user", "name").searched(["name", "email"])`. The list reads every column of its rows but those
`Table::unlisted` names, such as the body of an email, which only a record opened reads; the record's `FromRow` says
what it has without them, as `#[sqlx(default)]` does.

A table that keeps its deleted rows names the column that marks them, a boolean:
`Table::marks_deleted("deleted")`. A delete then writes `TRUE` into it, and no other statement sees the row again.

A record edited with a list of its own, as a room with its moderators, writes the rows of the other table in its own
transaction, with a hook that runs once its row is written, and another before it is deleted:

```rust
pub struct Room {
    pub id: i64,
    pub name: String,
    pub moderators: Vec<i64>,
}

impl Identifiable for Room {
    type Id = i64;

    fn id(&self) -> Option<i64> {
        (self.id != 0).then_some(self.id)
    }
}

pub fn with_moderators(rooms: SqlCrud<Sqlite, Room>) -> SqlCrud<Sqlite, Room> {
    rooms
        .after_save(|connection, id, room: &Room, _cx| {
            Box::pin(async move {
                sqlx::query("DELETE FROM moderator WHERE room_id = ?")
                    .bind(id)
                    .execute(&mut *connection)
                    .await
                    .or_failed()?;
                for user in &room.moderators {
                    sqlx::query("INSERT INTO moderator (room_id, user_id) VALUES (?, ?)")
                        .bind(id)
                        .bind(user)
                        .execute(&mut *connection)
                        .await
                        .or_failed()?;
                }
                Ok(())
            })
        })
        .before_delete(|connection, id, _cx| {
            Box::pin(async move {
                let deleted = sqlx::query("DELETE FROM moderator WHERE room_id = ?").bind(id);
                deleted.execute(connection).await.or_failed()?;
                Ok(())
            })
        })
}
```

An error of a hook leaves nothing written. `or_failed`, of `bails_sqlx::SqlResultExt`, gives the error of a statement of
`sqlx` as Bails' own, in a page too.

## The records in each request

`SqlCrud` hold the database's pool, but a page builds its components without a request. The application puts the
records into every request's extensions, and the components hold an
[`InRequest`](../crates/bails/src/data/in_request.rs), which finds them in each request:

```rust
pub const PRODUCTS: InRequest<Products> = InRequest::new();
```

A request that does not bring them is an internal error that names their type, and nothing of the request. A
`tower` layer (`Extension(products)` in Axum) or the tester's `with_extension` puts them there as well.

## The page

The panel's element holds the columns of the table, each a template of its cells, and the fields of the form, as any
panel's HTML writes them; the panel writes the rest: the toolbar with the search and «New», the table with a column
of actions, the dialogs and their buttons.

```html
<!-- src/shop.html -->
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<bails:head><title>Products</title></bails:head>
</head>
<body>
<div bails:id="notifications"></div>
<p bails:id="changes" role="status">0</p>
<div bails:id="products">
  <table bails:id="columns">
    <td bails:id="name">{{name}}</td>
    <td bails:id="category">{{category}}</td>
    <td bails:id="price" class="number">{{price}}</td>
    <td bails:id="added" class="date">{{added}}</td>
  </table>
  <div bails:id="form" class="product-form">
    <div class="field"><label><bails:message key="name">Name</bails:message>
      <input type="text" bails:id="name" maxlength="80"></label></div>
    <div class="field"><label><bails:message key="price">Price</bails:message>
      <input type="text" bails:id="price" inputmode="decimal"></label></div>
    <div class="field"><label bails:for="category"><bails:message
      key="category">Category</bails:message></label> <select bails:id="category"></select></div>
    <div class="field"><label bails:for="added"><bails:message
      key="added">Date added</bails:message></label> <input type="date" bails:id="added"></div>
  </div>
</div>
</body>
</html>
```

The page is a [`DataPage`](../crates/bails/src/page.rs). Its state keeps the panel's [`CrudState`]: the table's page,
sort and search, and the record the dialog edits with the version it was read at; never a page of rows. Its `load`
reads the page of rows the state asks for, as many as the panel shows, which the panel reads back:

```rust
#[derive(Default, Serialize, Deserialize)]
pub struct Shop {
    pub products: CrudState<Product, Filters>,
    /// How many products the user added, saved and deleted since opening the page.
    pub changes: u32,
}

pub struct Shown {
    pub products: TableData<Product>,
}

pub type View = Loaded<Shop, Shown>;

/// How many products a page of the table shows.
pub const PER_PAGE: u64 = 10;

#[template("shop.html")]
struct PageView;

/// The categories the drop-down offers, none first.
fn categories(_product: &Product) -> Vec<Option<Category>> {
    let mut categories = vec![None];
    categories.extend(Category::ALL.map(Some));
    categories
}

/// The name of a choice of the drop-down, its option's value and its label.
fn category_name(category: &Option<Category>) -> String {
    category.as_ref().map(Category::name).unwrap_or_default().to_owned()
}

/// The highest price of a toy.
fn toy_price_limit() -> Decimal {
    Decimal::new(20_000, 2)
}

pub struct ShopPage;

impl DataPage for ShopPage {
    type Params = ();
    type State = Shop;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: shop.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(PageView {
            notifications: Notifications::new(),
            changes: Label::new(InState(lens!(Shop => changes)))
                .with_markup_id()
                .on_announce(|changed: &Changed<Product>, page: &mut View, cx| {
                    match changed {
                        Changed::Added { .. } | Changed::Saved { .. } | Changed::Deleted { .. } => page.changes += 1,
                        // What a later version of the panel announces.
                        _ => {}
                    }
                    cx.add_self();
                }),
            products: Crud::new(PRODUCTS, InState(lens!(Shop => products)), |page: &View| {
                &page.data().products
            })
            .rows_per_page(PER_PAGE)
            .with_children(page_view::Products {
                columns: Columns::new(page_view::products::Columns {
                    name: Column::new(fields!(Product: name)).sortable("name"),
                    category: Column::new(fields!(Product: category)).sortable("category"),
                    price: Column::new(fields!(Product: price)).sortable("price"),
                    added: Column::new(fields!(Product: added)).sortable("added"),
                }),
                form: Container::new(page_view::products::Form {
                    name: TextField::new(lens!(Product => name)).required(),
                    price: TextField::new(lens!(Product => price))
                        .required()
                        .validator(Range::between(Decimal::new(1, 2), Decimal::new(9_999_999, 2))),
                    category: Dropdown::new(lens!(Product => category), categories)
                        .renderer((category_name, category_name))
                        .required(),
                    added: DatePicker::new(lens!(Product => added)).required(),
                }),
            })
            .describe(|product: &Product| product.name.clone())
            .validator(|product: &Product| match (product.category, product.price) {
                (Some(Category::Toys), Some(price)) if price > toy_price_limit() => {
                    Err(ValidationError::new("toy-too-expensive")
                        .with("max", toy_price_limit().to_string())
                        .at("price"))
                }
                _ => Ok(()),
            }),
        })
    }
}
```

The panel takes the struct the `#[template]` macro writes for its element (`with_children`), as a `Dialog` or a `Form`
does. The form's fields are components of the record, not of the page: `lens!(Product => name)`, which the panel points
at the record the dialog edits. They are any form fields: Bails' own, or the inputs of Advanced Widgets, as the
drop-down and the date picker here. A check of the whole record is the panel's `validator`; its error goes to the field
its `at` names.

A button among the fields that changes the record, as the «Add a line» of a list, keeps the input
(`Button::keep_input`) or skips its checks (`Button::skip_validation`): its handler gets the record, and the dialog
stays open. Every other button of the form saves the record, after its handler. Enter in a field is «Save».

`Crud::confirm_discard` has the dialog ask before it closes over changes. The browser sees those of the fields alone, not
what such a button changed: an element among the fields with `data-modified="true"` tells it.

The fields see the record alone, and not the page. Choices that come from the database are loaded for the request that
shows or takes them, by a [`Loader`](../crates/bails/src/load.rs), which gets the request's context; so they are neither
in the record nor in the page's state:

```rust
use bails::load::{Load, Loader};

/// Loads the names of the shop's suppliers.
#[derive(Clone)]
pub struct Suppliers;

impl<S: ?Sized> Loader<S> for Suppliers {
    type Key = ();
    type Value = Vec<String>;

    fn key(&self, _record: &S) {}

    async fn load(&self, _key: &(), cx: &PageContext<'_>) -> Result<Vec<String>> {
        let pool = cx
            .extension::<SqlitePool>()
            .ok_or_else(|| Error::forbidden("the request has no database"))?;
        sqlx::query_scalar("SELECT name FROM supplier ORDER BY name")
            .fetch_all(pool)
            .await
            .or_failed()
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Order {
    pub supplier: String,
}

pub fn supplier() -> impl Component<Order> {
    Dropdown::new(lens!(Order => supplier), Load::new(Suppliers, Vec::clone)).loads(Suppliers)
}
```

The key of a loader can hold what the choices depend on in the record, as the country whose towns they are. Two fields of
one loader and key share one load.

The record is kept in the page's state, which Bails stores with `postcard`: a format that does not name the types of
its values. A field whose `Deserialize` reads any form, as `rust_decimal`'s `Decimal` does by default, is kept in its
`str` form, as the price above.

The table is an `AntiliaTable`, which `Crud::table` gives to change: a row looks like its data with
`.table(|table| table.row_attributes(|product| TagAttributes::new().class_when("sold-out", …)))`.

## Saving, and what someone else saved

«Save» checks the form as any form; refused, the dialog stays open with the messages, and nothing is written. Taken,
the panel inserts the new record, or updates the one it read, at the version it read it at: the dialog closes, the
table loads its rows again, and a notification says «“Kite” was saved.», naming the record with `describe`.

When another user saved the record since the dialog opened it, the update changes nothing: the dialog stays open and
says that someone else changed it, so it was not saved. A delete is at the version read too. A record deleted since
closes the dialog with a warning that it is no longer in the list.

A rule of the application's own refuses a save or a delete with its reason, a text of the page, which the dialog
shows: `Saved::Refused` and `Written::Refused` of a `CrudProvider` hold a `Refusal`, and a hook of `SqlCrud` gives one as
its error, which leaves nothing written:

```rust
use bails::Text;
use bails::data::Refusal;

pub fn keeps_the_last(products: Products) -> Products {
    products.before_delete(|connection, _id, _cx| {
        Box::pin(async move {
            let count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM product");
            if count.fetch_one(connection).await.or_failed()? == 1 {
                return Err(Refusal::because(Text::new("last-product")).into());
            }
            Ok(())
        })
    })
}
```

## What the user may write

`Crud::permits` says which writes the user may do at all: without `Write::Create` there is no «New». What hangs on the
record is `Crud::permits_record`'s: the row of a record it refuses has no «Edit», or no «Delete», and an event made by
hand gets nowhere, as the panel asks it again of the record as the database holds it, before each write.

```rust
use antilia_widgets::crud::{Records, Write};

/// A product without a price yet can be deleted, one for sale only edited.
pub fn sold_stay<P: Records<Row = Product>>(panel: Crud<View, P>) -> Crud<View, P> {
    panel.permits_record(|write, product: &Product| match write {
        Write::Delete => product.price.is_none(),
        _ => true,
    })
}
```

The records a user may not even see are the scope's, above. A panel that permits only `Write::Delete` needs no element
and no component for the form's fields.

## What the panel announces

Once it wrote a record, the panel announces it to the whole page (#185): a `Changed` of the records' type, `Added` or
`Saved` with the record and its key, or `Deleted` with the key. Input refused, a record someone else changed and a
record gone since write nothing, and announce nothing. The components next to the panel hear it and update themselves,
without the panel knowing them, nor they the panel. The line `changes` of the page above counts so what the user added,
saved and deleted since opening the page.

`Changed` is `#[non_exhaustive]`, so a `match` on it ends with `_`, for what a later version of the panel announces.
A panel of other records announces a `Changed` of their type, which a listener of `Changed<Product>` does not hear. The
page's `load` runs again before the answer is rendered, so a listener that shows what the records hold, a count or
another list, only has itself rendered again. Without JavaScript the listener runs the same, in the event's request,
and the browser loads the page with it. The other way, what the page announces reaches the components of the dialog's
form too, on the record it edits, while the dialog is open: [`announce`](../crates/bails/src/announce.rs) says how.

## Keys

The browser names a row by its key, in a row's button and in the link of a row without JavaScript. The panel takes a
key only when it is the key of one of the rows its page loaded for the event, never as the browser sent it; it then
reads that record again, and keeps its key and version in the page's state, so the dialog saves that record whatever
the browser sends later. A made-up key, the key of a row on another page, of a record the user may not see or of one
deleted since, all get the same answer: a warning that the record is no longer in the list, and the list loaded again.
Nothing tells whether a record with that key exists.

The table sorts only by the keys its columns name: a sort by another key, such as `price_cents`, is refused (`404`),
as for every table of Bails (#151).

## Without JavaScript

The server writes the table whole, with the client or without it: its headers, its navigation, «New» and the actions of
its rows are links. Each link holds its row's key in the name of its event and has a key of its own, bound to the session
and the page, so a link to a row the panel did not write is refused (`403`). The dialogs are forms the browser posts; the
page loads again after each, with the dialog open or closed, and the messages that would be notifications are written in
the panel, above the table.

## Texts

The panel's texts are the widgets' (`antilia-crud-…`), in English, German, Spanish and French. A page words them its
own way in its template's bundle, as this one's dialogs say «New product». The plain key, `antilia-crud-new-title`, words
it for every panel of the page; the one that names a panel has the path of the part that shows it before:
`products-edit-title-` for the titles of the dialog that edits, `products-delete-` for that of the question.
The headers of the columns are the texts of their ids, `name`; the label a field's message names it by is the text
`label` of the field, at its path in the panel: `products-edit-form-fields-name-label = Name`. So these are the page's
texts:

```ftl
# texts/en/shop.ftl
products-edit-title-antilia-crud-new-title = New product
products-edit-title-antilia-crud-edit-title-record = Edit “{ $record }”
products-delete-antilia-crud-delete-title = Delete product
name = Name
price = Price
category = Category
added = Date added
products-edit-form-fields-name-label = Name
products-edit-form-fields-price-label = Price
products-edit-form-fields-category-label = Category
products-edit-form-fields-added-label = Date added
toy-too-expensive = A toy costs at most { $max }.
last-product = A shop sells one product at least.
```

and the application takes them with those of the forms and of the widgets, in each of its languages:

```rust
pub fn texts() -> Texts {
    Texts::builder()
        .dir("texts")
        .form_texts(&["en"])
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts are read")
}

pub fn app(mode: Mode, products: Products) -> App {
    App::builder()
        .mount::<ShopPage>("/")
        .extension(products)
        .texts(texts())
        .widgets()
        .mode(mode)
        .build()
}
```

The showcase has its own in English, Spanish, French and German, in `examples/showcase/texts/<language>/crud.ftl`, with
the messages of its form's checks worded for the shop.

## Testing

The panel's parts are at `<panel>:toolbar:search`, `<panel>:toolbar:new`, `<panel>:messages`, `<panel>:table`,
`<panel>:edit` (the dialog), `<panel>:edit:form`, whose fields are at `<panel>:edit:form:fields:<id>`, and
`<panel>:delete:confirm`, the question before a delete, which is a form too. With the tester, a row's button is the
table's event with the action and the key, as the browser sends it:

```rust
use antilia_widgets::crud::{DELETE_ACTION, EDIT_ACTION};
use antilia_widgets::table::ACTION_EVENT;
use bails_test::Tester;
use sqlx::sqlite::SqlitePoolOptions;

#[tokio::test]
async fn a_product_is_added_edited_and_deleted() {
    // One connection, kept: each to `sqlite::memory:` has a database of its own.
    let pool = SqlitePoolOptions::new().max_connections(1).idle_timeout(None).max_lifetime(None);
    let pool = pool.connect("sqlite::memory:").await.unwrap();
    sqlx::query(SCHEMA).execute(&pool).await.unwrap();
    let mut tester = Tester::new(app(Mode::Development, products(pool)));
    tester.start::<ShopPage>(()).await;

    tester.click("products:toolbar:new").await;
    tester.assert_text("products:edit:title", "New product");
    tester
        .form("products:edit:form")
        .fill("fields:name", "Kite")
        .fill("fields:price", "15.75")
        .select("fields:category", "Toys")
        .fill("fields:added", "2026-02-09")
        .submit_with("save")
        .await;
    tester.assert_contains("15.75");

    let edit = [("action", EDIT_ACTION), ("key", "1")];
    tester.fire_with("products:table", ACTION_EVENT, &edit).await;
    tester.assert_text("products:edit:title", "Edit “Kite”");
    tester
        .form("products:edit:form")
        .fill("fields:price", "17.50")
        .submit_with("save")
        .await;
    tester.assert_contains("17.50");

    let delete = [("action", DELETE_ACTION), ("key", "1")];
    tester.fire_with("products:table", ACTION_EVENT, &delete).await;
    tester.assert_contains("Delete product");
    tester.form("products:delete:confirm").submit().await;
    tester.assert_text("changes", "3");
}
```

[`examples/showcase/tests/crud.rs`](../examples/showcase/tests/crud.rs) drives the demo so, with and without the client,
on a database of SQLite in memory of its own for each test; the browser tests, in
[`crates/bails-browser-tests/tests/client/crud_panel.rs`](../crates/bails-browser-tests/tests/client/crud_panel.rs),
click through it in Chrome, with the widgets, with their scripts blocked and without JavaScript.

[`CrudState`]: ../crates/antilia-widgets/src/crud/mod.rs
