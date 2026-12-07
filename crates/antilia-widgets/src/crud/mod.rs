//! The CRUD panel (#155): the records of one type listed, searched, sorted and paged, created, edited and deleted,
//! with the widgets of Advanced Widgets: the screen a Wicket developer builds first, as one component.
//!
//! A [`Crud`] shows a toolbar with a search and the button «New»; the records, a page at a time, in the data table of
//! Advanced Widgets ([`AntiliaTable`]), each row with the actions «Edit» and «Delete»; a dialog with the
//! application's own form, which creates a record or edits one; and a dialog that asks before deleting one. The
//! records are [`Records`]: a [`DataProvider`](bails::data::DataProvider) that also gives a record with the version it
//! is at, and inserts, updates and deletes one, such as [`MemoryRecords`](bails::data::MemoryRecords) in tests and
//! `bails_sqlx::records::SqlRecords` over a table of SQLite or PostgreSQL. Its search is the records' filter, the text
//! the user typed.
//!
//! # HTML
//!
//! The panel's element holds two elements: one with the columns of the table, as an [`AntiliaTable`]'s HTML writes
//! them, each a template of its cells; and one with the fields that edit a record, as any panel's HTML writes them.
//! The panel writes the rest: the toolbar, the table, its actions, the dialogs and their buttons.
//!
//! ```html
//! <div bails:id="products">
//!   <table bails:id="columns">
//!     <td bails:id="name">{{name}}</td>
//!     <td bails:id="price" class="number">{{price}}</td>
//!   </table>
//!   <div bails:id="form">
//!     <p><label>Name <input type="text" bails:id="name"></label></p>
//!     <p><label>Price <input type="text" bails:id="price"></label></p>
//!   </div>
//! </div>
//! ```
//!
//! The panel takes the struct that the `#[template]` macro writes for its element ([`Crud::with_children`]), as a
//! [`Dialog`] or a [`Form`] takes theirs: at the columns' element, the [`Columns`], [`Column`]s as an
//! [`AntiliaTable`]'s; at the form's, a [`Container`] (or [`Fields`]) of components of the record, not of the page:
//! `TextField::new(lens!(Product => name))`, which the panel points at the record the dialog edits. The form holds
//! fields; a check of the whole record is a [validator](Crud::validator).
//!
//! # State and rows
//!
//! The panel keeps what it shows in a [`CrudState`] in the page's state, through a lens: the table's page, sort and
//! search, and the record the dialog edits, with the version it was read at. Never a page of rows: only the record
//! being edited is kept, so the state stays small. The record is stored as the rest of the state is, with `serde` in
//! a compact form that does not name its fields' types: a field whose `Deserialize` reads any form, as
//! `rust_decimal`'s `Decimal` does by default, is read back in its `str` form
//! (`#[serde(with = "rust_decimal::serde::str_option")]`). The panel lives in a [`DataPage`](bails::DataPage), whose
//! [`load`](bails::DataPage::load) reads the page of rows the state asks for with [`CrudState::rows`], as many a page
//! as the panel shows ([`Crud::rows_per_page`]), and which the panel reads with a function of the tree's state, as
//! Bails' own [`DataTable`](bails::table::DataTable) does.
//!
//! The records over a database hold its pool, which the application puts into every request's extensions: the page
//! and the panel hold an [`InRequest`](bails::data::InRequest), which finds them in each request.
//!
//! ```
//! use bails::data::{InRequest, MemoryRecords};
//! use bails::table::TableRows;
//! use bails::{Component, Container, DataPage, InState, Keyed, Loaded, PageContext, Result, TextField, lens};
//! use antilia_widgets::crud::{Columns, Crud, CrudState};
//! use antilia_widgets::fields;
//! use antilia_widgets::table::Column;
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Clone, Debug, Default, Serialize, Deserialize)]
//! struct Product {
//!     id: u64,
//!     name: String,
//! }
//!
//! impl Keyed for Product {
//!     type Key = u64;
//!
//!     fn key(&self) -> u64 {
//!         self.id
//!     }
//! }
//!
//! /// The products of the request, which the application puts into its extensions, as it would `SqlRecords`.
//! const PRODUCTS: InRequest<MemoryRecords<Product>> = InRequest::new();
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Shop {
//!     products: CrudState<Product>,
//! }
//!
//! struct Shown {
//!     products: TableRows<Product>,
//! }
//!
//! type View = Loaded<Shop, Shown>;
//!
//! // <div bails:id="products">
//! //   <table bails:id="columns"><td bails:id="name">{{name}}</td></table>
//! //   <div bails:id="form"><input type="text" bails:id="name"></div>
//! // </div>
//! # #[bails::template("tests/templates/crud_doc.html")]
//! # struct ShopView;
//!
//! struct ShopPage;
//!
//! impl DataPage for ShopPage {
//!     type Params = ();
//!     type State = Shop;
//!     type Data = Shown;
//!
//!     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
//!         Ok(Shop::default())
//!     }
//!
//!     async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
//!         Ok(Shown { products: shop.products.rows(&PRODUCTS, 10, cx).await? })
//!     }
//!
//!     fn build(_page: &View) -> Box<dyn Component<View>> {
//!         Box::new(ShopView {
//!             products: Crud::new(PRODUCTS, InState(lens!(Shop => products)), |page: &View| {
//!                 &page.data().products
//!             })
//!             .rows_per_page(10)
//!             .with_children(shop_view::Products {
//!                 columns: Columns::new(shop_view::products::Columns {
//!                     name: Column::new(fields!(Product: name)).sortable("name"),
//!                 }),
//!                 form: Container::new(shop_view::products::Form {
//!                     name: TextField::new(lens!(Product => name)).required(),
//!                 }),
//!             })
//!             .describe(|product: &Product| product.name.clone()),
//!         })
//!     }
//! }
//! ```
//!
//! # Keys
//!
//! The browser names a row by its key, in a row's action and in the link of a row without JavaScript. The panel takes
//! a key only when it is the key of one of the rows of the page its state shows, as the page's `load` read them for
//! the event: never as the browser sent it, as the table's sort keys (#151). It then reads the record with
//! [`get`](Records::get), with the version it is at, and keeps both in its state: the dialog saves that record, at
//! that version, whatever the browser sends. A key that is not one of those rows, made up or of a row gone since, and
//! a record the records no longer give, get the same answer: a warning that the record is no longer in the list, and
//! the list loaded again. It tells nothing about whether a record with that key exists.
//!
//! The link of a row without JavaScript holds its key in the name of its event ([`row_event`]), and each link has a
//! key of its own (#131): a link to a key the panel did not write is refused before the panel sees it.
//!
//! # Saving and deleting
//!
//! «Save» checks the form's input as any form does (#9), and the panel's validators; when they refuse it, the dialog
//! stays open with the messages. Then the panel inserts the new record, or updates the one it read at its version
//! ([`Written`]): saved, the dialog closes, the table loads its rows again and a notification says so, which the
//! page's [`Notifications`](crate::Notifications) shows. A record
//! changed since it was read is not overwritten: the dialog stays open and says so. A record gone since closes the
//! dialog with the warning above. «Delete» asks first, in a dialog of its own; the record is deleted at the version
//! it was read at, as it is updated.
//!
//! Every [`Records`] keeps to the records the user may see ([scope](Records#scope)): the panel shows, reads, updates
//! and deletes only those, as its records give them.
//!
//! # What it announces
//!
//! Once it wrote a record, the panel announces it to the whole page (#185, [`bails::announce`]): a [`Changed`] of its
//! records' type, the record added or saved with its key, or the key of the one deleted. The components next to it that show what
//! the records hold, a count, a summary, another list, hear it with
//! [`ComponentExt::on_announce`](bails::ComponentExt::on_announce) and update themselves, without the panel knowing
//! them, nor they the panel; the page's [`load`](bails::DataPage::load) reads their data again before they render.
//! A panel of `Product`s announces `Changed<Product>`, so the panels of other records are told apart. Nothing is
//! announced when nothing was written: input refused, or a record changed or gone since it was read.
//!
//! ```
//! # use bails::{ComponentExt, Container, Keyed};
//! # use antilia_widgets::crud::Changed;
//! # #[derive(Clone)] struct Product { id: u64, name: String }
//! # impl Keyed for Product { type Key = u64; fn key(&self) -> u64 { self.id } }
//! # struct Shop { last: String }
//! let summary = Container::empty().on_announce(|changed: &Changed<Product>, shop: &mut Shop, cx| {
//!     shop.last = match changed {
//!         Changed::Added { record, .. } | Changed::Saved { record, .. } => record.name.clone(),
//!         Changed::Deleted { key } => format!("#{key}"),
//!         _ => return,
//!     };
//!     cx.add(cx.path().clone());
//! });
//! ```
//!
//! # Without JavaScript
//!
//! Without the client, Bails' own [`DataTable`](bails::table::DataTable) shows the same rows, written by the server
//! from the same columns (#131): their templates filled as the built-in template engine of `@antilia/core` fills
//! them, `{{field}}`, `{{{field}}}` and `{{@number}}`, and the actions as links. The toolbar, the dialogs and their
//! forms work as without the client anywhere: links and posts, after which the browser loads the page. The messages
//! that would be notifications are written into the panel, above the table.
//!
//! Both tables are on the page; a style sheet shows one: the server's until the data table of Advanced Widgets has
//! drawn its rows, then that one alone. It tells by a hidden row the server writes into the body of the data table,
//! which `@antilia/core` replaces with the rows it draws: until Advanced Widgets marks a table that started
//! (reiern70/advanced-widgets#205). A browser without the client, or whose client fails to start the table, shows
//! the server's table.
//!
//! # Texts
//!
//! The panel's texts are the widgets' (`antilia-crud-…`, [`WidgetTextsExt`](crate::WidgetTextsExt)), and the headers'
//! and fields' the application's, as for any table and form. A record is named in its messages by what
//! [`describe`](Crud::describe) gives, «“Garden hose” was saved», or else as «the record».
//!
//! # Paths
//!
//! The panel's parts are at `<panel>:toolbar:search`, `<panel>:toolbar:new`, `<panel>:messages`, `<panel>:table` (the
//! data table), `<panel>:plain` (the server's), `<panel>:edit` (the dialog), `<panel>:edit:form`, whose fields are at
//! `<panel>:edit:form:fields:<id>`, and `<panel>:delete:confirm`. The links of the rows without JavaScript send the
//! panel its own events, the row's key in their names ([`row_event`]).

use std::borrow::Borrow;
use std::collections::HashMap;
use std::future::ready;
use std::str::FromStr;
use std::sync::Arc;

use bails::asset::Asset;
use bails::data::{KeyOf, Records, Versioned, Written};
use bails::form::{FeedbackPanel, Field, FormHandler, FormPart, Level, Submitter, ValidationError, Validator};
use bails::table::{self as core, TableRows, TableState};
use bails::{
    Announcement, Answer, Args, BoxFuture, Button, Child, Component, ComponentPath, Container, EachChild, Error,
    ErrorKind, Event, EventContext, Form, Head, HtmlWriter, Keyed, Lens, Link, Markup, Model, PageContext, Params,
    RenderContext, ResourceContext, Result, Template, TextField, TrustedHtml, WithChildren,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::dialog::{Dialog, DialogSize, DialogState};
use crate::look::{self, Look, Part, WidgetLook};
use crate::table::{self, AntiliaTable, Column, Extras};
use crate::{NotifyExt, assets};

#[bails::template("crud.html")]
struct CrudView;

/// The panel's style sheet, `crud.css`, this crate's own, not Advanced Widgets' (#119): the toolbar, the actions, and
/// which of the two tables shows (see [Without JavaScript](self#without-javascript)).
pub(crate) static CRUD_CSS: Asset = Asset::new(
    "widgets/crud.css",
    "text/css; charset=utf-8",
    include_bytes!("crud.css"),
);

/// The panel's parts, its children.
const TOOLBAR: &str = "toolbar";
const MESSAGES: &str = "messages";
const TABLE: &str = "table";
const PLAIN: &str = "plain";
const EDIT: &str = "edit";
const DELETE: &str = "delete";

/// The form of the dialog that edits, the dialog's child, and the place of its fields, the form's.
const EDIT_FORM: &str = "form";
const FIELDS: &str = "fields";

/// The panel's event that opens the dialog that edits the record of a row, sent by the row's link without
/// JavaScript: its name is this, `-` and the row's key, the hexadecimal digits of its bytes, `edit-3132` for the key
/// `12` ([`row_event`]). Each row's link has its own key (#131), so a key the panel did not write is refused.
pub const EDIT_EVENT: &str = "edit";

/// The panel's event that asks whether to delete the record of a row, as [`EDIT_EVENT`]: `delete-3132`.
pub const DELETE_EVENT: &str = "delete";

/// The name of the panel's `event`, [`EDIT_EVENT`] or [`DELETE_EVENT`], for the row whose key is `key`: `edit-3132`
/// for the key `12`. An event's name holds letters, digits and `-` alone, a key anything.
pub fn row_event(event: &str, key: &str) -> String {
    let mut name = String::with_capacity(event.len() + 1 + 2 * key.len());
    name.push_str(event);
    name.push('-');
    for byte in key.bytes() {
        name.push_str(&format!("{byte:02x}"));
    }
    name
}

/// The key of the row in the name of the panel's `event`, if it is one: the opposite of [`row_event`].
fn row_key(event: &str, name: &str) -> Option<Option<String>> {
    let digits = name.strip_prefix(event)?.strip_prefix('-')?;
    if digits.len() % 2 != 0 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Some(None);
    }
    let bytes: Option<Vec<u8>> = (0..digits.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok())
        .collect();
    Some(bytes.and_then(|bytes| String::from_utf8(bytes).ok()))
}

/// The row's action of the data table that edits its record, and the text of its button.
pub const EDIT_ACTION: &str = "antilia-crud-edit";

/// The row's action of the data table that asks whether to delete its record, and the text of its button.
pub const DELETE_ACTION: &str = "antilia-crud-delete";

/// The parts of a row's action, a small button.
const ROW_BUTTON: [Part; 2] = [Part::BUTTON, Part::BUTTON_SMALL];

/// The column of the rows' actions: its id in the server's table, its CSS class and the text of its header.
const ACTIONS: &str = "antilia-crud-actions";

/// The CSS class of the panel's element, of its data table and of the hidden row the data table holds until it
/// started.
const CLASS: &str = "antilia-crud";
const TABLE_CLASS: &str = "antilia-crud-table";
const WAITING: &str = "antilia-crud-waiting";

/// The rows a page shows when the panel is not told otherwise.
const ROWS_PER_PAGE: u64 = 10;

/// The texts of the panel's messages; those of a record that [`Crud::describe`] names end with `-record`.
const ADDED: &str = "antilia-crud-added";
const SAVED: &str = "antilia-crud-saved";
const DELETED: &str = "antilia-crud-deleted";
const CHANGED: &str = "antilia-crud-changed";
const DELETE_CHANGED: &str = "antilia-crud-delete-changed";
const GONE: &str = "antilia-crud-gone";
const QUESTION: &str = "antilia-crud-delete-question";

/// The markup of the panel's part `id`.
fn part_markup(id: &str) -> &'static Markup {
    <CrudView<(), (), (), (), ()> as Template>::markup()
        .find(id)
        .unwrap_or_else(|| panic!("crud.html has no `{id}`"))
}

/// What the panel announces to the whole page once it wrote a record (#185): see
/// [What it announces](self#what-it-announces).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Changed<R: Keyed> {
    /// A new record, as it was inserted, and the key its records gave it.
    Added {
        /// The key the records gave the new record.
        key: R::Key,
        /// The record, as the dialog's form left it.
        record: R,
    },
    /// A record, as it was updated.
    Saved {
        /// The record's key.
        key: R::Key,
        /// The record, as the dialog's form left it.
        record: R,
    },
    /// A record deleted.
    Deleted {
        /// The key of the record deleted.
        key: R::Key,
    },
}

/// What the page state keeps of a [`Crud`]: the table's page, sort and search, what the user typed into the search,
/// and the record a dialog edits or asks to delete, with the version it was read at. Never a page of rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CrudState<R> {
    table: TableState<String>,
    search: String,
    editing: Option<Editing<R>>,
    deleting: Option<Deleting>,
    edit: DialogState,
    delete: DialogState,
}

/// The record the dialog edits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Editing<R> {
    /// The key of the record, as the row showed it; `None` for a new one.
    key: Option<String>,
    /// The version it was read at.
    version: u64,
    /// The record, as the form changes it.
    draft: R,
}

/// The record the dialog asks to delete.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Deleting {
    key: String,
    version: u64,
    /// What [`Crud::describe`] named it.
    name: Option<String>,
}

impl<R> Default for CrudState<R> {
    fn default() -> Self {
        Self {
            table: TableState::default(),
            search: String::new(),
            editing: None,
            deleting: None,
            edit: DialogState::default(),
            delete: DialogState::default(),
        }
    }
}

impl<R> CrudState<R> {
    /// A panel at its first page, in its records' own order, without a search, and no dialog open.
    pub fn new() -> Self {
        Self::default()
    }

    /// The table's page, sort and search, which Bails' table and the data table of Advanced Widgets share.
    pub fn table(&self) -> &TableState<String> {
        &self.table
    }

    /// The table's page, sort and search, to change, as to search from the page's code.
    pub fn table_mut(&mut self) -> &mut TableState<String> {
        &mut self.table
    }

    /// What the user typed into the search's field.
    pub fn search(&self) -> &str {
        &self.search
    }

    /// The record the dialog edits, as the form changed it; `None` while it is closed.
    pub fn draft(&self) -> Option<&R> {
        self.editing.as_ref().map(|editing| &editing.draft)
    }

    /// Whether the dialog creates a record, rather than edits one.
    pub fn is_new(&self) -> bool {
        self.editing.as_ref().is_some_and(|editing| editing.key.is_none())
    }

    /// Reads the page of rows the state asks for from `records`, `per_page` a page, as many as the panel shows
    /// ([`Crud::rows_per_page`]): what the page's [`load`](bails::DataPage::load) keeps in its data for the panel.
    pub async fn rows<P>(&self, records: &P, per_page: u64, cx: &PageContext<'_>) -> Result<TableRows<R>>
    where
        P: Records<Row = R, Filter = String>,
        R: Keyed,
    {
        TableRows::load(records, &self.table, per_page, cx).await
    }
}

/// A part of the panel's state, through the panel's lens.
struct Within<T, R, X: ?Sized> {
    state: Arc<dyn Lens<T, Target = CrudState<R>>>,
    get: fn(&CrudState<R>) -> Option<&X>,
    get_mut: fn(&mut CrudState<R>) -> Option<&mut X>,
}

impl<T, R, X: ?Sized> Within<T, R, X> {
    fn new(
        state: &Arc<dyn Lens<T, Target = CrudState<R>>>,
        get: fn(&CrudState<R>) -> Option<&X>,
        get_mut: fn(&mut CrudState<R>) -> Option<&mut X>,
    ) -> Self {
        Self {
            state: Arc::clone(state),
            get,
            get_mut,
        }
    }
}

impl<T, R: 'static, X: ?Sized> Lens<T> for Within<T, R, X> {
    type Target = X;

    fn get<'s>(&self, state: &'s T) -> Option<&'s X> {
        self.state.get(state).and_then(self.get)
    }

    fn get_mut<'s>(&self, state: &'s mut T) -> Option<&'s mut X> {
        self.state.get_mut(state).and_then(self.get_mut)
    }
}

/// The lens of the table's state.
fn table_state<T, R>(state: &Arc<dyn Lens<T, Target = CrudState<R>>>) -> Within<T, R, TableState<String>> {
    Within::new(state, |crud| Some(&crud.table), |crud| Some(&mut crud.table))
}

/// The function that gives the rows the page loaded.
type RowsOf<T, R> = dyn for<'s> Fn(&'s T) -> &'s TableRows<R> + Send + Sync;

/// What names a record in the panel's messages.
type Describe<R> = dyn Fn(&R) -> String + Send + Sync;

/// `rows` as the function Bails' table takes.
fn rows_of<T, R>(rows: &Arc<RowsOf<T, R>>) -> impl for<'s> Fn(&'s T) -> &'s TableRows<R> + Send + Sync + 'static
where
    T: 'static,
    R: 'static,
{
    let rows = Arc::clone(rows);
    move |state| rows(state)
}

/// The CRUD panel: see the [module](self).
pub struct Crud<T, P: Records, K = ()> {
    records: P,
    state: Arc<dyn Lens<T, Target = CrudState<P::Row>>>,
    rows: Arc<RowsOf<T, P::Row>>,
    draft: Within<T, P::Row, P::Row>,
    table: AntiliaTable<T, P, PartColumns<K>>,
    parts: Arc<K>,
    per_page: u64,
    size: DialogSize,
    describe: Option<Box<Describe<P::Row>>>,
    validators: Vec<Box<dyn Validator<P::Row>>>,
    look: Arc<WidgetLook<T>>,
}

impl<T, P> Crud<T, P>
where
    T: 'static,
    P: Records<Filter = String> + Clone + 'static,
{
    /// A panel of `records`, which keeps what it shows in the [`CrudState`] `state` points at, and shows the rows
    /// `rows` reads from the tree's state, those the page's [`load`](bails::DataPage::load) read with
    /// [`CrudState::rows`]: `|page: &View| &page.data().products`. Ten rows a page; no columns and no form yet.
    pub fn new<L, G>(records: P, state: L, rows: G) -> Self
    where
        L: Lens<T, Target = CrudState<P::Row>> + 'static,
        G: for<'s> Fn(&'s T) -> &'s TableRows<P::Row> + Send + Sync + 'static,
    {
        let state: Arc<dyn Lens<T, Target = CrudState<P::Row>>> = Arc::new(state);
        let parts = Arc::new(());
        let table = AntiliaTable::new(records.clone(), table_state(&state))
            .rows_per_page(ROWS_PER_PAGE)
            .columns(PartColumns(Arc::clone(&parts)));
        let draft = Within::new(
            &state,
            |crud| crud.editing.as_ref().map(|editing| &editing.draft),
            |crud| crud.editing.as_mut().map(|editing| &mut editing.draft),
        );
        Self {
            records,
            state,
            rows: Arc::new(rows),
            draft,
            table,
            parts,
            per_page: ROWS_PER_PAGE,
            size: DialogSize::Medium,
            describe: None,
            validators: Vec::new(),
            look: Arc::new(WidgetLook::default()),
        }
    }
}

impl<T, P: Records, K> Crud<T, P, K> {
    /// The same panel, with the parts of its element: the struct that the `#[template]` macro writes for it, with
    /// the [`Columns`] of the table at its element `columns` and the form's fields at its element `form`, in a
    /// [`Container`] or [`Fields`].
    pub fn with_children<E>(self, parts: E) -> Crud<T, P, E> {
        let parts = Arc::new(parts);
        Crud {
            records: self.records,
            state: self.state,
            rows: self.rows,
            draft: self.draft,
            table: self.table.columns(PartColumns(Arc::clone(&parts))),
            parts,
            per_page: self.per_page,
            size: self.size,
            describe: self.describe,
            validators: self.validators,
            look: self.look,
        }
    }

    /// Shows `rows` rows a page, at least one: as many as the page's `load` reads with [`CrudState::rows`].
    pub fn rows_per_page(mut self, rows: u64) -> Self {
        self.per_page = rows.max(1);
        self.table = self.table.rows_per_page(rows);
        self
    }

    /// Names a record in the panel's messages and in the question before deleting it with what `describe` gives,
    /// such as its name.
    pub fn describe(mut self, describe: impl Fn(&P::Row) -> String + Send + Sync + 'static) -> Self {
        self.describe = Some(Box::new(describe));
        self
    }

    /// Checks the record with `validator` once the form's fields wrote their input into it, before it is saved. Its
    /// error is about the form, or about the field its [`at`](ValidationError::at) names from the form's element:
    /// `.at("price")`.
    pub fn validator(mut self, validator: impl Validator<P::Row> + 'static) -> Self {
        self.validators.push(Box::new(validator));
        self
    }

    /// The same panel, whose parts take the classes of the look `look` gives from the page's state, as those of the
    /// widgets inside the element of a [`Styled`](crate::Styled) one: its buttons, its table, the plain one too, and
    /// its dialogs' frames, to which it gives it; `btn btn-primary` for «New» in Bootstrap's. They take [the look
    /// around it](Look::around) without it (#301). The headers, bodies and footers of its dialogs keep Antilia's
    /// classes.
    pub fn look(mut self, look: impl Model<T, Value = Look> + 'static) -> Self
    where
        T: 'static,
    {
        self.look = Arc::new(WidgetLook::of(look));
        self
    }

    /// The size of the dialog that edits a record; medium by default.
    pub fn dialog_size(mut self, size: DialogSize) -> Self {
        self.size = size;
        self
    }

    /// The panel's state in `state`; an internal error when the lens points at nothing.
    fn crud<'s>(&self, state: &'s T) -> Result<&'s CrudState<P::Row>> {
        self.state.get(state).ok_or_else(missing_state)
    }

    /// The panel's state in `state`, to change; an internal error when the lens points at nothing.
    fn crud_mut<'s>(&self, state: &'s mut T) -> Result<&'s mut CrudState<P::Row>> {
        self.state.get_mut(state).ok_or_else(missing_state)
    }

    /// What names `record` in the messages, if the panel names records.
    fn name_of(&self, record: &P::Row) -> Option<String> {
        self.describe.as_ref().map(|describe| describe(record))
    }
}

/// The parts of the panel's element are the struct that the `#[template]` macro writes for it.
impl<T, P: Records, K> WithChildren for Crud<T, P, K> {
    type Children = K;
}

/// A part of the panel's element, as [`Crud::with_children`] takes them: the table's [`Columns`], or the form's
/// fields, a [`Container`] or [`Fields`].
pub trait CrudPart<R>: Send + Sync {
    /// The columns of the table, if the part is the table's.
    fn columns(&self) -> Option<&dyn EachChild<Column<R>>> {
        None
    }

    /// The form's fields, a component of the record, if the part is the form's.
    fn fields(&self) -> Option<&dyn Component<R>> {
        None
    }
}

/// The columns of the panel's table: the struct that the `#[template]` macro writes for the element `columns`, with
/// a [`Column`] of the records at each id, as an [`AntiliaTable`] takes them ([`AntiliaTable::columns`]).
pub struct Columns<C>(C);

impl<C> Columns<C> {
    /// The columns `columns`.
    pub fn new(columns: C) -> Self {
        Self(columns)
    }
}

impl<C> WithChildren for Columns<C> {
    type Children = C;
}

impl<R, C: EachChild<Column<R>> + Send + Sync> CrudPart<R> for Columns<C> {
    fn columns(&self) -> Option<&dyn EachChild<Column<R>>> {
        Some(&self.0)
    }
}

impl<R: 'static, C: EachChild<Column<R>> + Send + Sync + 'static> Borrow<dyn CrudPart<R>> for Columns<C> {
    fn borrow(&self) -> &(dyn CrudPart<R> + 'static) {
        self
    }
}

/// The form's fields as any component of the record, such as a panel of its own template, whose fields' lenses
/// point into the record. A [`Container`] needs no `Fields`.
pub struct Fields<D>(D);

impl<D> Fields<D> {
    /// The fields `fields`.
    pub fn new(fields: D) -> Self {
        Self(fields)
    }
}

impl<D: WithChildren> WithChildren for Fields<D> {
    type Children = D::Children;
}

impl<R, D: Component<R>> CrudPart<R> for Fields<D> {
    fn fields(&self) -> Option<&dyn Component<R>> {
        Some(&self.0)
    }
}

impl<R: 'static, D: Component<R> + 'static> Borrow<dyn CrudPart<R>> for Fields<D> {
    fn borrow(&self) -> &(dyn CrudPart<R> + 'static) {
        self
    }
}

/// A [`Container`] of the struct that the `#[template]` macro writes for the element `form`, with fields whose
/// lenses point into the record: `TextField::new(lens!(Product => name))`.
impl<R, C> CrudPart<R> for Container<C>
where
    Container<C>: Component<R>,
{
    fn fields(&self) -> Option<&dyn Component<R>> {
        Some(self)
    }
}

impl<R: 'static, C: 'static> Borrow<dyn CrudPart<R>> for Container<C>
where
    Container<C>: Component<R>,
{
    fn borrow(&self) -> &(dyn CrudPart<R> + 'static) {
        self
    }
}

/// The columns of the panel's parts, for its [`AntiliaTable`].
struct PartColumns<K>(Arc<K>);

impl<R: 'static, K: EachChild<dyn CrudPart<R>>> EachChild<Column<R>> for PartColumns<K> {
    fn each_child<'a>(&'a self, visit: &mut dyn FnMut(&'static str, &'a Column<R>)) {
        self.0.each_child(&mut |_, part| {
            if let Some(columns) = part.columns() {
                columns.each_child(visit);
            }
        });
    }
}

/// The panel's parts in its element: see [`Crud::elements`].
struct Elements<'s, 'm, R> {
    columns: &'m Markup,
    form: &'m Markup,
    fields: &'s dyn Component<R>,
}

fn parts_missing(markup: &Markup) -> Error {
    Error::new(
        ErrorKind::Internal,
        format!(
            "the element of a Crud holds an element with the table's `Columns` and one with the form's fields, a \
             `Container` or `Fields`, given by `with_children`, but the one at {} does not",
            markup.location()
        ),
    )
}

fn missing_state() -> Error {
    Error::new(
        ErrorKind::Internal,
        "the lens of the CRUD panel's state points at nothing",
    )
}

/// What the browser asks of a row's record.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Act {
    Edit,
    Delete,
}

impl<T, P, K> Crud<T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter = String> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
    KeyOf<P>: FromStr,
    K: EachChild<dyn CrudPart<P::Row>> + Send + Sync + 'static,
{
    /// The parts of the panel in its element `markup`: the elements of the columns and of the form, and the form's
    /// fields.
    fn elements<'s, 'm>(&'s self, markup: &'m Markup) -> Result<Elements<'s, 'm, P::Row>> {
        let mut columns = None;
        let mut form = None;
        self.parts.each_child(&mut |id, part| {
            if columns.is_none() && part.columns().is_some() {
                columns = Some(id);
            }
            if form.is_none()
                && let Some(fields) = part.fields()
            {
                form = Some((id, fields));
            }
        });
        let find = |id: &str| markup.children().find(|child| child.id() == id);
        match (columns.and_then(find), form) {
            (Some(columns), Some((id, fields))) => match find(id) {
                Some(form) => Ok(Elements { columns, form, fields }),
                None => Err(parts_missing(markup)),
            },
            _ => Err(parts_missing(markup)),
        }
    }

    /// Opens the dialog that edits, or the one that asks to delete, the record of the row whose key is `key`: see
    /// [Keys](self#keys). `crud` is the panel's path.
    async fn act(
        &self,
        act: Act,
        key: &str,
        state: &mut T,
        cx: &mut EventContext<'_>,
        crud: &ComponentPath,
    ) -> Result<()> {
        // Only the key of a row of the page the state shows, as the page read them for this event.
        let shown = (self.rows)(state).find(key).map(Keyed::key);
        let found = match shown {
            Some(key) => self
                .records
                .get(&key, &cx.page_context())
                .await?
                .map(|versioned| (key, versioned)),
            None => None,
        };
        let Some((key, Versioned { record, version })) = found else {
            return gone(cx, crud);
        };
        let name = self.name_of(&record);
        let panel = self.crud_mut(state)?;
        match act {
            Act::Edit => {
                panel.editing = Some(Editing {
                    key: Some(key.to_string()),
                    version,
                    draft: record,
                });
                panel.edit.open(cx, below(crud, &[EDIT]));
            }
            Act::Delete => {
                panel.deleting = Some(Deleting {
                    key: key.to_string(),
                    version,
                    name,
                });
                panel.delete.open(cx, below(crud, &[DELETE]));
            }
        }
        Ok(())
    }

    /// Saves the record the dialog edits: see [Saving and deleting](self#saving-and-deleting).
    async fn save(&self, state: &mut T, cx: &mut EventContext<'_>, crud: &ComponentPath) -> Result<()> {
        let Some(editing) = self.crud(state)?.editing.clone() else {
            return Ok(());
        };
        let (key, written) = match &editing.key {
            None => (
                self.records.insert(&editing.draft, &cx.page_context()).await?,
                Written::Done,
            ),
            Some(key) => {
                let key = parse_key::<P>(key)?;
                let written = self
                    .records
                    .update(&key, editing.version, &editing.draft, &cx.page_context())
                    .await?;
                (key, written)
            }
        };
        match written {
            Written::Done => {
                close_edit(self.crud_mut(state)?, cx, crud);
                let done = if editing.key.is_none() { ADDED } else { SAVED };
                let text = named(cx, done, self.name_of(&editing.draft).as_deref())?;
                say(cx, crud, Level::Success, text);
                refresh(cx, crud);
                let record = editing.draft;
                cx.announce(match editing.key {
                    None => Changed::Added { key, record },
                    Some(_) => Changed::Saved { key, record },
                });
            }
            Written::Changed => {
                let form = path_below(crud, &[EDIT, EDIT_FORM]);
                let text = cx.text(CHANGED)?;
                cx.message_for(form.clone(), Level::Error, text);
                cx.add(form.as_str());
            }
            Written::Gone => {
                close_edit(self.crud_mut(state)?, cx, crud);
                gone(cx, crud)?;
            }
        }
        Ok(())
    }

    /// Deletes the record the dialog asked about: see [Saving and deleting](self#saving-and-deleting).
    async fn remove(&self, state: &mut T, cx: &mut EventContext<'_>, crud: &ComponentPath) -> Result<()> {
        let panel = self.crud_mut(state)?;
        let Some(deleting) = panel.deleting.take() else {
            panel.delete.close(cx, below(crud, &[DELETE]));
            return Ok(());
        };
        let key = parse_key::<P>(&deleting.key)?;
        let written = self.records.delete(&key, deleting.version, &cx.page_context()).await?;
        self.crud_mut(state)?.delete.close(cx, below(crud, &[DELETE]));
        let (level, text) = match written {
            Written::Done => {
                let text = named(cx, DELETED, deleting.name.as_deref())?;
                cx.announce(Changed::<P::Row>::Deleted { key });
                (Level::Success, text)
            }
            Written::Changed => (Level::Warning, cx.text(DELETE_CHANGED)?),
            Written::Gone => (Level::Warning, cx.text(GONE)?),
        };
        say(cx, crud, level, text);
        refresh(cx, crud);
        Ok(())
    }

    /// The toolbar: the search and the button «New».
    fn toolbar(&self) -> impl Component<T> + '_ {
        let search = Arc::clone(&self.state);
        let new = Arc::clone(&self.state);
        Container::new(crud_view::Toolbar {
            search: Form::new(crud_view::toolbar::Search {
                text: TextField::new(Within::new(
                    &self.state,
                    |crud| Some(&crud.search),
                    |crud| Some(&mut crud.search),
                )),
                find: look::dressed(Button::new(|_: &mut T, _: &mut EventContext<'_>| {}), &[Part::BUTTON]),
            })
            // A form around the panel leaves the search alone (#163).
            .independent()
            // The search keeps the records it finds, from the first page; the table loads them.
            .on_submit(move |state: &mut T, cx: &mut EventContext<'_>| {
                if let Some(crud) = search.get_mut(state) {
                    let text = crud.search.trim().to_owned();
                    crud.table.set_filter(text);
                }
                let crud = ancestor(cx.path(), 2);
                refresh(cx, &crud);
            }),
            new: look::dressed(
                Link::new(move |state: &mut T, cx: &mut EventContext<'_>| {
                    let crud = ancestor(cx.path(), 2);
                    if let Some(panel) = new.get_mut(state) {
                        panel.editing = Some(Editing {
                            key: None,
                            version: 0,
                            draft: P::Row::default(),
                        });
                        panel.edit.open(cx, below(&crud, &[EDIT]));
                    }
                }),
                &[Part::BUTTON, Part::BUTTON_PRIMARY],
            ),
        })
    }

    /// Bails' own table of the same rows, for a browser without JavaScript; when `rendering`, with the templates of
    /// its cells and the links of its actions, which only rendering needs.
    fn plain(
        &self,
        columns: &Markup,
        state: &T,
        rendering: Option<&RenderContext<'_>>,
    ) -> Result<core::DataTable<T, P::Row, String>> {
        let shown = (self.rows)(state);
        let numbers: Arc<HashMap<String, u64>> = Arc::new(
            shown
                .rows()
                .iter()
                .zip(shown.first().saturating_add(1)..)
                .map(|(row, number)| (row.key().to_string(), number))
                .collect(),
        );
        let mut plain = core::DataTable::new(table_state(&self.state), rows_of(&self.rows));
        for child in columns.children() {
            let column = self.table.column(child.id()).ok_or_else(|| {
                Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the CRUD panel has no column `{}`, which its HTML has at {}",
                        child.id(),
                        child.location()
                    ),
                )
            })?;
            let template = match rendering {
                Some(cx) => table::template(child, cx)?,
                None => String::new(),
            };
            plain = plain.column(Filled {
                id: child.id().to_owned(),
                header: column.header_key().unwrap_or(child.id()).to_owned(),
                sort: column.sort().map(str::to_owned),
                class: child
                    .element()
                    .and_then(|element| element.attribute("class"))
                    .map(str::to_owned),
                template,
                numbers: Arc::clone(&numbers),
            });
        }
        let links = match rendering {
            Some(cx) => {
                let urls = (self.rows)(state)
                    .rows()
                    .iter()
                    .map(|row| {
                        let key = row.key().to_string();
                        let edit = cx.link_url(&row_event(EDIT_EVENT, &key));
                        let delete = cx.link_url(&row_event(DELETE_EVENT, &key));
                        (key, [edit, delete])
                    })
                    .collect();
                Some(Links {
                    urls,
                    texts: [cx.text(EDIT_ACTION)?, cx.text(DELETE_ACTION)?],
                    button: self.look.get(state, cx).classes(&ROW_BUTTON),
                })
            }
            None => None,
        };
        Ok(plain.column(RowLinks(links)))
    }

    /// The dialog that creates or edits a record, its fields those of the panel's element `form`.
    fn edit_dialog<'a>(&'a self, parts: &Elements<'a, 'a, P::Row>) -> impl Component<T> + 'a {
        let state = Arc::clone(&self.state);
        Dialog::new(Within::new(
            &self.state,
            |crud| Some(&crud.edit),
            |crud| Some(&mut crud.edit),
        ))
        .size(self.size)
        .on_close(move |state_: &mut T, _cx: &mut EventContext<'_>| {
            if let Some(crud) = state.get_mut(state_) {
                crud.editing = None;
            }
        })
        .with_children(crud_view::Edit {
            title: Title(self),
            form: EditForm::new(self, parts.form, parts.fields),
        })
    }

    /// The dialog that asks whether to delete a record.
    fn delete_dialog(&self) -> impl Component<T> + '_ {
        let state = Arc::clone(&self.state);
        Dialog::new(Within::new(
            &self.state,
            |crud| Some(&crud.delete),
            |crud| Some(&mut crud.delete),
        ))
        .size(DialogSize::Small)
        .on_close(move |state_: &mut T, _cx: &mut EventContext<'_>| {
            if let Some(crud) = state.get_mut(state_) {
                crud.deleting = None;
            }
        })
        .with_children(crud_view::Delete {
            confirm: ConfirmForm::new(self),
        })
    }

    /// The panel's part `id`, its element in `markup`, the panel's.
    fn part<'a>(&'a self, markup: &'a Markup, state: &T, id: &str) -> Result<Option<Child<'a, T>>> {
        let parts = self.elements(markup)?;
        let columns = parts.columns;
        Ok(match id {
            TOOLBAR => Some(Child::owned(Box::new(self.toolbar()), part_markup(TOOLBAR))),
            MESSAGES => Some(Child::owned(Box::new(FeedbackPanel::of("")), part_markup(MESSAGES))),
            TABLE => Some(Child::owned(Box::new(Listed(self)), columns)),
            PLAIN => Some(Child::owned(
                Box::new(look::dressed(self.plain(columns, state, None)?, &[Part::TABLE])),
                part_markup(PLAIN),
            )),
            EDIT => Some(Child::owned(Box::new(self.edit_dialog(&parts)), part_markup(EDIT))),
            DELETE => Some(Child::owned(Box::new(self.delete_dialog()), part_markup(DELETE))),
            _ => None,
        })
    }
}

impl<T, P, K> Component<T> for Crud<T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter = String> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
    KeyOf<P>: FromStr,
    K: EachChild<dyn CrudPart<P::Row>> + Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        if cx.markup_id(markup).is_none() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("a Crud needs an element of its own, at {}", markup.location()),
            ));
        }
        let parts = self.elements(markup)?;
        let columns = parts.columns;
        let shown = (self.rows)(state);
        if shown.per_page() != self.per_page {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the page loaded {} rows a page for the CRUD panel at `{}`, which shows {}: give \
                     `CrudState::rows` the panel's `rows_per_page`",
                    shown.per_page(),
                    cx.path(),
                    self.per_page
                ),
            ));
        }
        let plain = look::dressed(self.plain(columns, state, Some(cx))?, &[Part::TABLE]);
        cx.append_attribute("class", CLASS, " ");
        cx.open_tag(markup);
        cx.render_child(TOOLBAR, &self.toolbar(), part_markup(TOOLBAR), state)?;
        cx.render_child(MESSAGES, &FeedbackPanel::of(""), part_markup(MESSAGES), state)?;
        cx.render_child(TABLE, &Listed(self), columns, state)?;
        cx.render_child(PLAIN, &plain, part_markup(PLAIN), state)?;
        cx.render_child(EDIT, &self.edit_dialog(&parts), part_markup(EDIT), state)?;
        cx.render_child(DELETE, &self.delete_dialog(), part_markup(DELETE), state)?;
        cx.close_tag(markup);
        Ok(())
    }

    /// Its parts are named after its id, and its handlers render them again (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &T, id: &str) -> Option<Child<'a, T>> {
        self.part(markup, state, id).ok().flatten()
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        for id in [TOOLBAR, MESSAGES, TABLE, PLAIN, EDIT, DELETE] {
            if let Some(child) = self.part(markup, state, id)? {
                visit(id, child)?;
            }
        }
        Ok(())
    }

    /// The events of a row's links without JavaScript, [`EDIT_EVENT`] and [`DELETE_EVENT`], with the row's key.
    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut T,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let name = event.name();
        let (act, key) = match (row_key(EDIT_EVENT, name), row_key(DELETE_EVENT, name)) {
            (Some(key), _) => (Act::Edit, key),
            (_, Some(key)) => (Act::Delete, key),
            _ => {
                let error = Error::new(ErrorKind::NotFound, format!("a Crud takes no `{name}` events"));
                return Box::pin(ready(Err(error)));
            }
        };
        Box::pin(async move {
            let crud = cx.path().clone();
            match key {
                Some(key) => self.act(act, &key, state, cx, &crud).await,
                None => gone(cx, &crud),
            }
        })
    }

    /// Gives its parts, its table and its dialogs its own look, if it has one (#301).
    fn provide(&self, state: &T, given: &mut bails::Given<'_>) {
        self.look.provide(state, given);
    }

    fn head(&self, _state: &T, head: &mut Head<'_>) -> Result<()> {
        head.style(assets::THEMES_CSS.url());
        head.style(assets::LOOK_CSS.url());
        head.style(assets::DATA_TABLE_CSS.url());
        // The buttons' styles, `.ant-button`, which Advanced Widgets ships in the wizard's style sheet and the
        // uploader's alone; the wizard's other rules are its own classes'. Until a style sheet of the buttons' own
        // ships: reiern70/advanced-widgets#206.
        head.style(assets::WIZARD_CSS.url());
        head.style(CRUD_CSS.url());
        Ok(())
    }
}

/// The path below `crud` at `ids`, as text.
fn below(crud: &ComponentPath, ids: &[&str]) -> String {
    path_below(crud, ids).as_str().to_owned()
}

/// The path below `crud` at `ids`.
fn path_below(crud: &ComponentPath, ids: &[&str]) -> ComponentPath {
    let mut path = crud.clone();
    for id in ids {
        path.push(id).expect("the ids of the panel's parts are path segments");
    }
    path
}

/// The path `up` segments above `path`.
fn ancestor(path: &ComponentPath, up: usize) -> ComponentPath {
    let mut path = path.clone();
    for _ in 0..up {
        path = path.parent().unwrap_or_default();
    }
    path
}

/// The key the panel's state keeps, as the records take it.
fn parse_key<P>(key: &str) -> Result<KeyOf<P>>
where
    P: Records,
    KeyOf<P>: FromStr,
{
    key.parse().map_err(|_| {
        Error::new(
            ErrorKind::Internal,
            format!("the CRUD panel keeps the key `{key}`, which is no key of its records"),
        )
    })
}

/// The text `key`, of the record `name` names when there is one: `<key>-record`, with the name as `record`.
fn named(cx: &EventContext<'_>, key: &str, name: Option<&str>) -> Result<String> {
    match name {
        Some(name) => cx.text_with(&format!("{key}-record"), &Args::new().with("record", name)),
        None => cx.text(key),
    }
}

/// Tells the user `text`: as a notification by Ajax, else in the panel's messages, which the page the browser loads
/// next shows, since notifications need the client.
fn say(cx: &mut EventContext<'_>, crud: &ComponentPath, level: Level, text: String) {
    if cx.is_ajax() {
        cx.notify(level, text);
    } else {
        cx.message_for(crud.clone(), level, text);
    }
}

/// Loads the rows of both tables again by Ajax, after they changed; without it, the browser loads the whole page.
fn refresh(cx: &mut EventContext<'_>, crud: &ComponentPath) {
    if cx.is_ajax() {
        table::reload(cx, &below(crud, &[TABLE]));
        cx.add(below(crud, &[PLAIN]));
    }
}

/// The answer to a key that is not one of the rows shown, or of a record gone since: a warning, and the rows again.
fn gone(cx: &mut EventContext<'_>, crud: &ComponentPath) -> Result<()> {
    let text = cx.text(GONE)?;
    say(cx, crud, Level::Warning, text);
    refresh(cx, crud);
    Ok(())
}

/// Closes the dialog that edits, forgetting the record.
fn close_edit<R>(panel: &mut CrudState<R>, cx: &mut EventContext<'_>, crud: &ComponentPath) {
    panel.editing = None;
    panel.edit.close(cx, below(crud, &[EDIT]));
}

/// The data table of Advanced Widgets in the panel, with the column of the rows' actions; the panel answers those.
struct Listed<'a, T, P: Records, K>(&'a Crud<T, P, K>);

impl<T, P, K> Component<T> for Listed<'_, T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter = String> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
    KeyOf<P>: FromStr,
    K: EachChild<dyn CrudPart<P::Row>> + Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        let button = self.0.look.get(state, cx).classes(&ROW_BUTTON);
        let mut buttons = HtmlWriter::new();
        for (index, action) in [EDIT_ACTION, DELETE_ACTION].into_iter().enumerate() {
            if index > 0 {
                buttons.markup(" ");
            }
            buttons.markup("<button type=\"button\"");
            buttons.attribute("class", &format!("{button} {action}"));
            buttons.attribute("data-dt-action", action);
            buttons.markup(">");
            buttons.text(&cx.text(action)?);
            buttons.markup("</button>");
        }
        let extras = Extras {
            class: TABLE_CLASS,
            column: (ACTIONS, cx.text(ACTIONS)?, buttons.into_string()),
            waiting: WAITING,
        };
        self.0.table.render_with(markup, state, Some(&extras), cx)
    }

    fn child<'b>(&'b self, markup: &'b Markup, state: &T, id: &str) -> Option<Child<'b, T>> {
        self.0.table.child(markup, state, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        self.0.table.for_each_child(markup, state, visit)
    }

    /// A row's action edit or delete is the panel's; the others, as paging and sorting, the table's.
    fn on_event<'b>(
        &'b self,
        event: &'b Event,
        state: &'b mut T,
        cx: &'b mut EventContext<'_>,
    ) -> BoxFuture<'b, Result<()>> {
        let act = (event.name() == table::ACTION_EVENT)
            .then(|| event.form().get(table::ACTION_FIELD))
            .flatten()
            .and_then(|action| match action {
                EDIT_ACTION => Some(Act::Edit),
                DELETE_ACTION => Some(Act::Delete),
                _ => None,
            });
        match act {
            Some(act) => Box::pin(async move {
                cx.keep_page();
                let key = event.form().get(table::KEY_FIELD).unwrap_or_default();
                let crud = ancestor(cx.path(), 1);
                self.0.act(act, key, state, cx, &crud).await
            }),
            None => self.0.table.on_event(event, state, cx),
        }
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, T>) {
        self.0.table.on_announcement(announcement);
    }

    fn on_resource<'b>(
        &'b self,
        name: &'b str,
        params: &'b Params,
        state: &'b mut T,
        cx: &'b ResourceContext<'_>,
    ) -> BoxFuture<'b, Result<Answer>> {
        self.0.table.on_resource(name, params, state, cx)
    }

    fn resource_body(&self, name: &str) -> bails::ResourceBody {
        self.0.table.resource_body(name)
    }

    fn head(&self, state: &T, head: &mut Head<'_>) -> Result<()> {
        self.0.table.head(state, head)
    }
}

/// A column of Bails' table, from a column of the data table: its cells filled from its template.
struct Filled {
    id: String,
    header: String,
    sort: Option<String>,
    class: Option<String>,
    template: String,
    /// The numbers of the rows shown, by key.
    numbers: Arc<HashMap<String, u64>>,
}

impl<T, R: Keyed + Serialize> core::Column<T, R> for Filled {
    fn id(&self) -> &str {
        &self.id
    }

    fn header(&self) -> &str {
        &self.header
    }

    fn sort(&self) -> Option<&str> {
        self.sort.as_deref()
    }

    fn css_class(&self) -> Option<&str> {
        self.class.as_deref()
    }

    fn cell<'a>(&'a self, row: &R) -> Box<dyn Component<T> + 'a> {
        let key = row.key().to_string();
        let meta = json!({
            "key": key,
            "number": self.numbers.get(&key),
            "selected": false,
        });
        let data = serde_json::to_value(row).unwrap_or(Value::Null);
        Box::new(Cell(fill(&self.template, &data, &meta)))
    }
}

/// The links of the rows' actions: the URLs of each row's, by its key, and their texts, «Edit» and «Delete».
struct Links {
    urls: HashMap<String, [String; 2]>,
    texts: [String; 2],
    /// The classes of the links, buttons in the panel's look.
    button: String,
}

/// The column of the rows' actions in Bails' table: links to the panel's events.
struct RowLinks(Option<Links>);

impl<T, R: Keyed> core::Column<T, R> for RowLinks {
    fn id(&self) -> &str {
        ACTIONS
    }

    fn css_class(&self) -> Option<&str> {
        Some(ACTIONS)
    }

    fn cell<'a>(&'a self, row: &R) -> Box<dyn Component<T> + 'a> {
        let Some((links, urls)) = self
            .0
            .as_ref()
            .and_then(|links| Some((links, links.urls.get(&row.key().to_string())?)))
        else {
            return Box::new(Cell(String::new()));
        };
        let mut out = HtmlWriter::new();
        for (index, action) in [EDIT_ACTION, DELETE_ACTION].into_iter().enumerate() {
            if index > 0 {
                out.markup(" ");
            }
            out.markup("<a");
            out.attribute("class", &format!("{} {action}", links.button));
            out.attribute("href", &urls[index]);
            out.markup(">");
            out.text(&links.texts[index]);
            out.markup("</a>");
        }
        Box::new(Cell(out.into_string()))
    }
}

/// A cell of Bails' table: markup the panel made, into the cell's `<span>`.
struct Cell(String);

impl<T> Component<T> for Cell {
    fn render(&self, markup: &Markup, _state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.open_tag(markup);
        cx.out().trusted(&TrustedHtml::trust(self.0.clone()));
        cx.close_tag(markup);
        Ok(())
    }
}

/// Fills `template` as the built-in template engine of `@antilia/core` does in the browser (`templates.js`):
/// `{{path}}` is the value at the dotted `path` of `data`, escaped, `{{{path}}}` the value as it is, a path that
/// starts with `@` one of `meta`'s, as `{{@number}}`, and nothing for a value that is not there or null.
fn fill(template: &str, data: &Value, meta: &Value) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(at) = rest.find("{{") {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        match placeholder(rest) {
            Some((path, raw, length)) => {
                let value = match path.strip_prefix('@') {
                    Some(path) => lookup(meta, path),
                    None => lookup(data, path),
                };
                if let Some(value) = value.filter(|value| !value.is_null()) {
                    let text = js_string(value);
                    if raw {
                        out.push_str(&text);
                    } else {
                        escape(&text, &mut out);
                    }
                }
                rest = &rest[length..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The placeholder `text` starts with: its path, whether it is raw (`{{{ }}}`) and its length.
fn placeholder(text: &str) -> Option<(&str, bool, usize)> {
    [("{{{", "}}}", true), ("{{", "}}", false)]
        .into_iter()
        .find_map(|(open, close, raw)| {
            let inner = text.strip_prefix(open)?;
            let start = inner.len() - inner.trim_start().len();
            let after = &inner[start..];
            let at = usize::from(after.starts_with('@'));
            let length = after[at..]
                .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.')))
                .unwrap_or(after.len() - at);
            if length == 0 {
                return None;
            }
            let path = &after[..at + length];
            let tail = &after[at + length..];
            let spaces = tail.len() - tail.trim_start().len();
            tail[spaces..].starts_with(close).then(|| {
                let used = open.len() + start + path.len() + spaces + close.len();
                (path, raw, used)
            })
        })
}

/// The value at the dotted `path` of `value`, as JavaScript reads `value.a.b`.
fn lookup<'v>(value: &'v Value, path: &str) -> Option<&'v Value> {
    path.split('.').try_fold(value, |value, name| match value {
        Value::Object(object) => object.get(name),
        Value::Array(items) => name.parse::<usize>().ok().and_then(|index| items.get(index)),
        _ => None,
    })
}

/// `value` as JavaScript's `String(value)` writes it.
fn js_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(value) => value.to_string(),
        Value::Number(number) => match (number.as_i64(), number.as_u64(), number.as_f64()) {
            (Some(number), _, _) => number.to_string(),
            (_, Some(number), _) => number.to_string(),
            (_, _, Some(number)) if number.fract() == 0.0 && number.abs() < 1e21 => format!("{number:.0}"),
            _ => number.to_string(),
        },
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(|item| if item.is_null() { String::new() } else { js_string(item) })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// Writes `text` into `out` escaped as the built-in engine escapes it.
fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
}

/// The title of the dialog that edits: a new record, or one edited.
struct Title<'a, T, P: Records, K>(&'a Crud<T, P, K>);

impl<T, P, K> Component<T> for Title<'_, T, P, K>
where
    T: Send + Sync,
    P: Records,
    K: Send + Sync,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        let new = self.0.state.get(state).is_some_and(CrudState::is_new);
        let text = cx.text(if new {
            "antilia-crud-new-title"
        } else {
            "antilia-crud-edit-title"
        })?;
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

/// The form of the dialog that edits, made anew for each render and each event: its messages, the application's
/// fields, «Save» and «Cancel».
struct EditForm<'a, T, P: Records, K> {
    crud: &'a Crud<T, P, K>,
    form: Box<dyn Component<T> + 'a>,
}

impl<'a, T, P, K> EditForm<'a, T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter = String> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
    KeyOf<P>: FromStr,
    K: EachChild<dyn CrudPart<P::Row>> + Send + Sync + 'static,
{
    fn new(crud: &'a Crud<T, P, K>, markup: &'a Markup, fields: &'a dyn Component<P::Row>) -> Self {
        let state = Arc::clone(&crud.state);
        let form = Form::new(crud_view::edit::Form {
            messages: FeedbackPanel::within_parent(),
            fields: DraftFields {
                draft: &crud.draft,
                panel: fields,
                markup,
            },
            save: look::dressed(
                Button::new(|_: &mut T, _: &mut EventContext<'_>| {}),
                &[Part::BUTTON, Part::BUTTON_PRIMARY],
            ),
            cancel: look::dressed(
                Link::new(move |state_: &mut T, cx: &mut EventContext<'_>| {
                    // `<panel>:edit:form:cancel`
                    let crud = ancestor(cx.path(), 3);
                    if let Some(panel) = state.get_mut(state_) {
                        close_edit(panel, cx, &crud);
                    }
                }),
                &[Part::BUTTON],
            ),
        });
        Self {
            crud,
            form: Box::new(form),
        }
    }
}

/// The form's elements are those of the panel's template; the struct names them for the template's check.
impl<T, P: Records, K> WithChildren for EditForm<'_, T, P, K> {
    type Children = crud_view::edit::Form<(), (), (), ()>;
}

impl<T, P, K> Component<T> for EditForm<'_, T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter = String> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
    KeyOf<P>: FromStr,
    K: EachChild<dyn CrudPart<P::Row>> + Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        self.form.render(markup, state, cx)
    }

    fn child<'b>(&'b self, markup: &'b Markup, state: &T, id: &str) -> Option<Child<'b, T>> {
        self.form.child(markup, state, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        self.form.for_each_child(markup, state, visit)
    }

    /// Saves the record once the form took the input: `<panel>:edit:form`.
    fn on_event<'b>(
        &'b self,
        event: &'b Event,
        state: &'b mut T,
        cx: &'b mut EventContext<'_>,
    ) -> BoxFuture<'b, Result<()>> {
        if event.name() != "submit" {
            return self.form.on_event(event, state, cx);
        }
        Box::pin(async move {
            let crud = ancestor(cx.path(), 2);
            self.crud.save(state, cx, &crud).await
        })
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, T>) {
        self.form.on_announcement(announcement);
    }

    fn provide(&self, state: &T, given: &mut bails::Given<'_>) {
        self.form.provide(state, given);
    }

    fn form_part(&self) -> Option<FormPart<'_, T>> {
        Some(FormPart::Form(self))
    }
}

impl<T, P, K> FormHandler<T> for EditForm<'_, T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter = String> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
    KeyOf<P>: FromStr,
    K: EachChild<dyn CrudPart<P::Row>> + Send + Sync + 'static,
{
    /// The panel's validators, their paths from the form's element.
    fn validate(&self, state: &T) -> Vec<ValidationError> {
        let Some(record) = self.crud.draft.get(state) else {
            return Vec::new();
        };
        self.crud
            .validators
            .iter()
            .filter_map(|validator| validator.validate(record).err())
            .map(|error| match error.path() {
                Some(path) => {
                    let path = format!("{FIELDS}{}{path}", ComponentPath::SEPARATOR);
                    error.at(path)
                }
                None => error,
            })
            .collect()
    }

    fn submit(&self, _state: &mut T, _cx: &mut EventContext<'_>) {}

    /// Shows the input refused in the dialog, which stays open.
    fn refuse(&self, _state: &mut T, cx: &mut EventContext<'_>) {
        let form = cx.path().as_str().to_owned();
        cx.add(form);
    }

    /// A form around the panel leaves the dialog's form alone (#163): only «Save» submits it.
    fn independent(&self) -> bool {
        true
    }
}

/// The application's fields, in the dialog's form, writing into the record the dialog edits: its element is the
/// panel's `form`, in the page's template.
struct DraftFields<'a, T, R> {
    draft: &'a Within<T, R, R>,
    panel: &'a dyn Component<R>,
    markup: &'a Markup,
}

impl<T, R> Component<T> for DraftFields<'_, T, R>
where
    T: Send + Sync,
    R: Send + Sync + 'static,
{
    fn render(&self, _markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        match self.draft.get(state) {
            Some(record) => self.panel.render(self.markup, record, cx),
            None => Ok(()),
        }
    }

    fn child<'b>(&'b self, _markup: &'b Markup, state: &T, id: &str) -> Option<Child<'b, T>> {
        let record = self.draft.get(state)?;
        let child = self.panel.child(self.markup, record, id)?;
        let markup = child.markup();
        Some(Child::owned(
            Box::new(OnDraft {
                draft: self.draft,
                child,
            }),
            markup,
        ))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        let Some(record) = self.draft.get(state) else {
            return Ok(());
        };
        self.panel.for_each_child(self.markup, record, &mut |id, child| {
            let markup = child.markup();
            visit(
                id,
                Child::owned(
                    Box::new(OnDraft {
                        draft: self.draft,
                        child,
                    }),
                    markup,
                ),
            )
        })
    }

    fn head(&self, state: &T, head: &mut Head<'_>) -> Result<()> {
        match self.draft.get(state) {
            Some(record) => self.panel.head(record, head),
            None => Ok(()),
        }
    }

    fn provide(&self, state: &T, given: &mut bails::Given<'_>) {
        if let Some(record) = self.draft.get(state) {
            self.panel.provide(record, given);
        }
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, T>) {
        announcement.within(
            |state| self.draft.get_mut(state),
            |record| self.panel.on_announcement(record),
        );
    }
}

/// A component of the record, in the tree of the page: it reads and writes the record the dialog edits.
struct OnDraft<'a, T, R> {
    draft: &'a Within<T, R, R>,
    child: Child<'a, R>,
}

impl<T: Send + Sync, R: Send + Sync + 'static> OnDraft<'_, T, R> {
    fn inner(&self) -> &dyn Component<R> {
        self.child.component()
    }
}

/// No record is edited: the dialog closed since the page was rendered.
fn no_draft() -> Error {
    Error::new(ErrorKind::NotFound, "the CRUD panel edits no record")
}

impl<T: Send + Sync, R: Send + Sync + 'static> Component<T> for OnDraft<'_, T, R> {
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        match self.draft.get(state) {
            Some(record) => self.inner().render(markup, record, cx),
            None => Ok(()),
        }
    }

    fn is_visible(&self, state: &T) -> bool {
        self.draft
            .get(state)
            .is_some_and(|record| self.inner().is_visible(record))
    }

    fn is_enabled(&self, state: &T) -> bool {
        self.draft
            .get(state)
            .is_some_and(|record| self.inner().is_enabled(record))
    }

    fn placeholder(&self) -> bool {
        self.inner().placeholder()
    }

    fn has_markup_id(&self) -> bool {
        self.inner().has_markup_id()
    }

    fn child<'b>(&'b self, markup: &'b Markup, state: &T, id: &str) -> Option<Child<'b, T>> {
        let record = self.draft.get(state)?;
        let child = self.inner().child(markup, record, id)?;
        let markup = child.markup();
        Some(Child::owned(
            Box::new(OnDraft {
                draft: self.draft,
                child,
            }),
            markup,
        ))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        let Some(record) = self.draft.get(state) else {
            return Ok(());
        };
        self.inner().for_each_child(markup, record, &mut |id, child| {
            let markup = child.markup();
            visit(
                id,
                Child::owned(
                    Box::new(OnDraft {
                        draft: self.draft,
                        child,
                    }),
                    markup,
                ),
            )
        })
    }

    fn on_event<'b>(
        &'b self,
        event: &'b Event,
        state: &'b mut T,
        cx: &'b mut EventContext<'_>,
    ) -> BoxFuture<'b, Result<()>> {
        match self.draft.get_mut(state) {
            Some(record) => self.inner().on_event(event, record, cx),
            None => Box::pin(ready(Err(no_draft()))),
        }
    }

    fn on_resource<'b>(
        &'b self,
        name: &'b str,
        params: &'b Params,
        state: &'b mut T,
        cx: &'b ResourceContext<'_>,
    ) -> BoxFuture<'b, Result<Answer>> {
        match self.draft.get_mut(state) {
            Some(record) => self.inner().on_resource(name, params, record, cx),
            None => Box::pin(ready(Err(no_draft()))),
        }
    }

    fn resource_body(&self, name: &str) -> bails::ResourceBody {
        self.inner().resource_body(name)
    }

    fn head(&self, state: &T, head: &mut Head<'_>) -> Result<()> {
        match self.draft.get(state) {
            Some(record) => self.inner().head(record, head),
            None => Ok(()),
        }
    }

    fn provide(&self, state: &T, given: &mut bails::Given<'_>) {
        if let Some(record) = self.draft.get(state) {
            self.inner().provide(record, given);
        }
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, T>) {
        announcement.within(
            |state| self.draft.get_mut(state),
            |record| self.inner().on_announcement(record),
        );
    }

    fn form_part(&self) -> Option<FormPart<'_, T>> {
        Some(match self.inner().form_part()? {
            FormPart::Form(_) => FormPart::Form(self),
            FormPart::Field(_) => FormPart::Field(self),
            FormPart::Button(_) => FormPart::Button(self),
        })
    }

    fn type_name(&self) -> &'static str {
        self.inner().type_name()
    }
}

/// A form inside the record's fields: its checks and handlers see the record, and the forms around it see what it is,
/// one that is independent or that checks its input as the user types (#384).
impl<T: Send + Sync, R: Send + Sync + 'static> FormHandler<T> for OnDraft<'_, T, R> {
    fn validate(&self, state: &T) -> Vec<ValidationError> {
        match (self.inner().form_part(), self.draft.get(state)) {
            (Some(FormPart::Form(form)), Some(record)) => form.validate(record),
            _ => Vec::new(),
        }
    }

    fn submit(&self, state: &mut T, cx: &mut EventContext<'_>) {
        if let (Some(FormPart::Form(form)), Some(record)) = (self.inner().form_part(), self.draft.get_mut(state)) {
            form.submit(record, cx);
        }
    }

    fn refuse(&self, state: &mut T, cx: &mut EventContext<'_>) {
        if let (Some(FormPart::Form(form)), Some(record)) = (self.inner().form_part(), self.draft.get_mut(state)) {
            form.refuse(record, cx);
        }
    }

    fn independent(&self) -> bool {
        matches!(self.inner().form_part(), Some(FormPart::Form(form)) if form.independent())
    }

    fn validates_as_typed(&self) -> bool {
        matches!(self.inner().form_part(), Some(FormPart::Form(form)) if form.validates_as_typed())
    }

    fn validated(&self, state: &mut T, cx: &mut EventContext<'_>) {
        if let (Some(FormPart::Form(form)), Some(record)) = (self.inner().form_part(), self.draft.get_mut(state)) {
            form.validated(record, cx);
        }
    }
}

/// A field of the record: it writes into the record, and the forms around it see what it is, one that takes files or
/// that takes at most so many characters (#384).
impl<T: Send + Sync, R: Send + Sync + 'static> Field<T> for OnDraft<'_, T, R> {
    fn update<'b>(
        &'b self,
        input: &'b [String],
        state: &'b mut T,
        cx: &'b PageContext<'_>,
    ) -> BoxFuture<'b, std::result::Result<(), ValidationError>> {
        match (self.inner().form_part(), self.draft.get_mut(state)) {
            (Some(FormPart::Field(field)), Some(record)) => field.update(input, record, cx),
            _ => Box::pin(ready(Ok(()))),
        }
    }

    fn takes_files(&self) -> bool {
        matches!(self.inner().form_part(), Some(FormPart::Field(field)) if field.takes_files())
    }

    fn max_length(&self) -> Option<usize> {
        match self.inner().form_part() {
            Some(FormPart::Field(field)) => field.max_length(),
            _ => None,
        }
    }
}

impl<T: Send + Sync, R: Send + Sync + 'static> Submitter<T> for OnDraft<'_, T, R> {
    fn validates(&self) -> bool {
        match self.inner().form_part() {
            Some(FormPart::Button(button)) => button.validates(),
            _ => true,
        }
    }

    fn submit(&self, state: &mut T, cx: &mut EventContext<'_>) {
        if let (Some(FormPart::Button(button)), Some(record)) = (self.inner().form_part(), self.draft.get_mut(state)) {
            button.submit(record, cx);
        }
    }
}

/// The form of the dialog that asks whether to delete a record: the question, «Delete» and «Cancel».
struct ConfirmForm<'a, T, P: Records, K> {
    crud: &'a Crud<T, P, K>,
    form: Box<dyn Component<T> + 'a>,
}

impl<'a, T, P, K> ConfirmForm<'a, T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter = String> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
    KeyOf<P>: FromStr,
    K: EachChild<dyn CrudPart<P::Row>> + Send + Sync + 'static,
{
    fn new(crud: &'a Crud<T, P, K>) -> Self {
        let state = Arc::clone(&crud.state);
        let form = Form::new(crud_view::delete::Confirm {
            question: Question(crud),
            yes: look::dressed(
                Button::new(|_: &mut T, _: &mut EventContext<'_>| {}),
                &[Part::BUTTON, Part::BUTTON_DANGER],
            ),
            no: look::dressed(
                Link::new(move |state_: &mut T, cx: &mut EventContext<'_>| {
                    // `<panel>:delete:confirm:no`
                    let crud = ancestor(cx.path(), 3);
                    if let Some(panel) = state.get_mut(state_) {
                        panel.deleting = None;
                        panel.delete.close(cx, below(&crud, &[DELETE]));
                    }
                }),
                &[Part::BUTTON],
            ),
        });
        Self {
            crud,
            form: Box::new(form),
        }
    }
}

/// The form's elements are those of the panel's template; the struct names them for the template's check.
impl<T, P: Records, K> WithChildren for ConfirmForm<'_, T, P, K> {
    type Children = crud_view::delete::Confirm<(), (), ()>;
}

impl<T, P, K> Component<T> for ConfirmForm<'_, T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter = String> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
    KeyOf<P>: FromStr,
    K: EachChild<dyn CrudPart<P::Row>> + Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        self.form.render(markup, state, cx)
    }

    fn child<'b>(&'b self, markup: &'b Markup, state: &T, id: &str) -> Option<Child<'b, T>> {
        self.form.child(markup, state, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        self.form.for_each_child(markup, state, visit)
    }

    /// Deletes the record once the form was sent: `<panel>:delete:confirm`.
    fn on_event<'b>(
        &'b self,
        event: &'b Event,
        state: &'b mut T,
        cx: &'b mut EventContext<'_>,
    ) -> BoxFuture<'b, Result<()>> {
        if event.name() != "submit" {
            return self.form.on_event(event, state, cx);
        }
        Box::pin(async move {
            let crud = ancestor(cx.path(), 2);
            self.crud.remove(state, cx, &crud).await
        })
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, T>) {
        self.form.on_announcement(announcement);
    }

    fn provide(&self, state: &T, given: &mut bails::Given<'_>) {
        self.form.provide(state, given);
    }

    fn form_part(&self) -> Option<FormPart<'_, T>> {
        Some(FormPart::Form(self))
    }
}

impl<T, P, K> FormHandler<T> for ConfirmForm<'_, T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter = String> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
    KeyOf<P>: FromStr,
    K: EachChild<dyn CrudPart<P::Row>> + Send + Sync + 'static,
{
    fn validate(&self, _state: &T) -> Vec<ValidationError> {
        Vec::new()
    }

    fn submit(&self, _state: &mut T, _cx: &mut EventContext<'_>) {}

    /// A form around the panel leaves the question alone (#163): only «Delete» submits it.
    fn independent(&self) -> bool {
        true
    }
}

/// The question before deleting a record, which names it if the panel names records.
struct Question<'a, T, P: Records, K>(&'a Crud<T, P, K>);

impl<T, P, K> Component<T> for Question<'_, T, P, K>
where
    T: Send + Sync,
    P: Records,
    K: Send + Sync,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        let name = self
            .0
            .state
            .get(state)
            .and_then(|crud| crud.deleting.as_ref())
            .and_then(|deleting| deleting.name.as_deref());
        let text = match name {
            Some(name) => cx.text_with(&format!("{QUESTION}-record"), &Args::new().with("record", name))?,
            None => cx.text(QUESTION)?,
        };
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use bails_test::Probe;

    use super::*;

    #[test]
    fn the_templates_are_filled_as_the_built_in_engine_fills_them() {
        let data = json!({
            "name": "Ana <b>",
            "price": 12.5,
            "count": 3.0,
            "tags": ["a", null, "b"],
            "nested": { "city": "Lima" },
            "none": null,
            "html": "<em>x</em>",
        });
        let meta = json!({ "number": 7, "key": "42" });
        assert_eq!(fill("{{name}}", &data, &meta), "Ana &lt;b&gt;");
        assert_eq!(
            fill("{{{html}}} {{ html }}", &data, &meta),
            "<em>x</em> &lt;em&gt;x&lt;/em&gt;"
        );
        assert_eq!(fill("{{price}}/{{count}}", &data, &meta), "12.5/3");
        assert_eq!(fill("{{tags}}", &data, &meta), "a,,b");
        assert_eq!(fill("{{nested.city}}", &data, &meta), "Lima");
        assert_eq!(
            fill("[{{none}}][{{missing}}][{{nested.missing.deeper}}]", &data, &meta),
            "[][][]"
        );
        assert_eq!(fill("#{{@number}} {{@key}}", &data, &meta), "#7 42");
        assert_eq!(fill("{{{name}}", &data, &meta), "{Ana &lt;b&gt;");
        assert_eq!(fill("{{ not a path }} {{}} {", &data, &meta), "{{ not a path }} {{}} {");
        assert_eq!(fill("no placeholders", &data, &meta), "no placeholders");
    }

    #[test]
    fn a_row_s_key_goes_into_the_name_of_its_event_and_back() {
        assert_eq!(row_event(EDIT_EVENT, "12"), "edit-3132");
        assert_eq!(row_event(DELETE_EVENT, "a b.é"), "delete-6120622ec3a9");
        assert_eq!(row_event(EDIT_EVENT, ""), "edit-");
        for key in ["12", "a b.é", "", "~&=-"] {
            assert_eq!(
                row_key(EDIT_EVENT, &row_event(EDIT_EVENT, key)),
                Some(Some(key.to_owned()))
            );
        }
        assert_eq!(row_key(EDIT_EVENT, "delete-3132"), None, "another event");
        assert_eq!(row_key(EDIT_EVENT, "edit"), None);
        assert_eq!(row_key(EDIT_EVENT, "editor-31"), None);
        assert_eq!(row_key(EDIT_EVENT, "edit-313"), Some(None), "an odd number of digits");
        assert_eq!(row_key(EDIT_EVENT, "edit-zz"), Some(None), "no digits");
        assert_eq!(row_key(EDIT_EVENT, "edit-+f"), Some(None), "no sign");
        assert_eq!(row_key(EDIT_EVENT, "edit-ff"), Some(None), "no UTF-8");
    }

    /// The panel's whole state, as the page's.
    struct Whole;

    impl Lens<CrudState<()>> for Whole {
        type Target = CrudState<()>;

        fn get<'s>(&self, state: &'s CrudState<()>) -> Option<&'s CrudState<()>> {
            Some(state)
        }

        fn get_mut<'s>(&self, state: &'s mut CrudState<()>) -> Option<&'s mut CrudState<()>> {
            Some(state)
        }
    }

    #[test]
    fn a_component_of_the_record_forwards_every_answer_of_what_it_wraps() {
        let state: Arc<dyn Lens<CrudState<()>, Target = CrudState<()>>> = Arc::new(Whole);
        let draft = Within::new(
            &state,
            |crud| crud.editing.as_ref().map(|editing| &editing.draft),
            |crud| crud.editing.as_mut().map(|editing| &mut editing.draft),
        );
        for probe in Probe::ALL {
            let wrapper = OnDraft {
                draft: &draft,
                child: Child::owned(Box::new(probe), Markup::empty()),
            };
            probe.assert_forwarded_by::<CrudState<()>>(&wrapper);
        }
    }

    #[test]
    fn the_panel_s_template_has_its_parts() {
        let ids: Vec<&str> = <CrudView<(), (), (), (), ()> as Template>::markup()
            .children()
            .map(Markup::id)
            .collect();
        assert_eq!(ids, [TOOLBAR, MESSAGES, PLAIN, EDIT, DELETE]);
        let form: Vec<&str> = part_markup(EDIT)
            .find(EDIT_FORM)
            .expect("the dialog has its form")
            .children()
            .map(Markup::id)
            .collect();
        assert_eq!(form, [MESSAGES, FIELDS, "save", "cancel"]);
    }
}
