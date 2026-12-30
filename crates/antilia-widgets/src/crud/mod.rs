//! The CRUD panel (#155): the records of one type listed, searched, sorted and paged, created, edited and deleted,
//! with the widgets of Advanced Widgets: the screen a Wicket developer builds first, as one component.
//!
//! A [`Crud`] shows a toolbar with a search and the button «New»; the records, a page at a time, in the data table of
//! Advanced Widgets ([`AntiliaTable`]), each row with the actions «Edit» and «Delete»; a dialog with the
//! application's own form, which creates a record or edits one; and a dialog that asks before deleting one. The
//! records are [`Identifiable`], and their storage a [`CrudProvider`]: a [`DataProvider`]
//! that also finds a record with the version it is at, and saves and deletes one, such as [`MemoryCrud`](bails::data::MemoryCrud) in tests and
//! `bails_sqlx::records::SqlCrud` over a table of SQLite or PostgreSQL. Its search is the records' filter, the text
//! the user typed.
//!
//! # HTML
//!
//! The panel's element holds two elements: one with the columns of the table, as an [`AntiliaTable`]'s HTML writes
//! them, each a template of its cells; and one with the fields that edit a record, as any panel's HTML writes them.
//! The panel writes the rest: the toolbar, the table, its actions, the dialogs and their buttons. A panel that only
//! [lists](ReadOnly), or that only [deletes](Crud::permits), has no form's element.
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
//! `TextField::new(lens!(Product => name))`, which the panel points at the record the dialog edits. A check of
//! the whole record is a [validator](Crud::validator). A [`Button`] among the fields that
//! [keeps the input](Button::keep_input) or [skips the checks](Button::skip_validation), as an «Add a line» does, runs
//! its handler on the record and leaves the dialog open; the panel saves for every other one, as for «Save».
//!
//! # State and rows
//!
//! The panel keeps what it shows in a [`CrudState`] in the page's state, through a lens: the table's page, sort and
//! search, and the record the dialog edits, with the version it was read at. Never a page of rows: only the record
//! being edited is kept, so the state stays small. The record is stored as the rest of the state is, with `serde` in
//! a compact form that does not name its fields' types: a field whose `Deserialize` reads any form, as
//! `rust_decimal`'s `Decimal` does by default, is read back in its `str` form
//! (`#[serde(with = "rust_decimal::serde::str_option")]`). The panel lives in a [`DataPage`], whose
//! [`load`](bails::DataPage::load) reads the page of rows the state asks for with [`CrudState::rows`], as many a page
//! as the panel shows ([`Crud::rows_per_page`]), a [`TableData`], and which the panel reads with a function of the
//! tree's state, as an [`AntiliaTable`] does.
//!
//! The records over a database hold its pool, which the application puts into every request's extensions: the page
//! and the panel hold an [`InRequest`](bails::data::InRequest), which finds them in each request.
//!
//! ```
//! use bails::data::{Identifiable, InRequest, MemoryCrud};
//! use bails::{Component, Container, DataPage, InState, Loaded, PageContext, Result, TextField, lens};
//! use antilia_widgets::crud::{Columns, Crud, CrudState};
//! use antilia_widgets::fields;
//! use antilia_widgets::table::{Column, TableData};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Clone, Debug, Default, Serialize, Deserialize)]
//! struct Product {
//!     id: u64,
//!     name: String,
//! }
//!
//! impl Identifiable for Product {
//!     type Id = u64;
//!
//!     fn id(&self) -> Option<u64> {
//!         (self.id != 0).then_some(self.id)
//!     }
//! }
//!
//! /// The products of the request, which the application puts into its extensions, as it would `SqlCrud`.
//! const PRODUCTS: InRequest<MemoryCrud<Product>> = InRequest::new();
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Shop {
//!     products: CrudState<Product>,
//! }
//!
//! struct Shown {
//!     products: TableData<Product>,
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
//! The browser names a row by its key, in a row's action, sent by the client or by its link without JavaScript. The
//! panel takes
//! a key only when it is the key of one of the rows of the page its state shows, as the page's `load` read them for
//! the event: never as the browser sent it, as the table's sort keys (#151). It then reads the record with
//! [`find`](CrudProvider::find), with the version it is at, and keeps both in its state: the dialog saves that record, at
//! that version, whatever the browser sends. A key that is not one of those rows, made up or of a row gone since, and
//! a record the records no longer give, get the same answer: a warning that the record is no longer in the list, and
//! the list loaded again. It tells nothing about whether a record with that key exists.
//!
//! The link of a row's action without JavaScript holds the action and the key in the name of its event
//! ([`link_event`](crate::table::link_event)), and each link has a key of its own (#131): a link to an action or a key
//! the panel did not write is refused before the panel sees it.
//!
//! # Foreign keys
//!
//! A record that points at a record of other records keeps a [`Reference`], its id and its
//! label, and the form chooses it with an [`Autocomplete`](crate::Autocomplete) over a [`Lookup`] of those records:
//! the label shows in the form and, as the reference's `Display`, in the table.
//!
//! # Saving and deleting
//!
//! «Save» checks the form's input as any form does (#9), and the panel's validators; when they refuse it, the dialog
//! stays open with the messages. Then the panel saves the record ([`CrudProvider::save`]): a new one is inserted, and
//! the one it read is updated at its version ([`Saved`]). Saved, the dialog closes, the table loads its rows again
//! and a notification says so, which the page's [`Notifications`](crate::Notifications) shows. A record changed
//! since it was read is not overwritten: the dialog stays open and says so. A record gone since closes the dialog
//! with the warning above. An edited draft whose id is not the one it was read with is refused; a new one may carry the
//! key the user wrote, in the form's [key fields](Crud::key_fields), which take input only while the record is new; a key
//! another record has keeps the dialog open, with a message on those fields ([`Saved::Taken`]). One the storage
//! refuses for its values keeps the dialog open too, and says why by the kind of constraint they break, on the form's
//! fields the refusal names, or above the form when it has none of them ([`Saved::Refused`]). «Delete» asks first, in a
//! dialog of its own; the record is deleted at the version it was read at ([`Written`]): one gone since gets the warning
//! above, and one the storage refuses to delete keeps the dialog open, which says so.
//! A refusal with a [reason](bails::data::Refusal::because) says that, in place of the panel's text.
//!
//! Every [`CrudProvider`] keeps to the records the user may see ([scope](CrudProvider#scope)): the panel shows,
//! reads, saves and deletes only those, as its records give them.
//!
//! # What it announces
//!
//! Once it wrote a record, the panel announces it to the whole page (#185, [`bails::announce`]): a [`Changed`] of its
//! records' type, the record added or saved with its key, or the key of the one deleted. The components next to it that show what
//! the records hold, a count, a summary, another list, hear it with
//! [`ComponentExt::on_announce`] and update themselves, without the panel knowing
//! them, nor they the panel; the page's [`load`](bails::DataPage::load) reads their data again before they render.
//! A panel of `Product`s announces `Changed<Product>`, so the panels of other records are told apart. Nothing is
//! announced when nothing was written: input refused, or a record changed or gone since it was read.
//!
//! ```
//! # use bails::{ComponentExt, Container};
//! # use bails::data::Identifiable;
//! # use antilia_widgets::crud::Changed;
//! # #[derive(Clone)] struct Product { id: u64, name: String }
//! # impl Identifiable for Product { type Id = u64; fn id(&self) -> Option<u64> { Some(self.id) } }
//! # struct Shop { last: String }
//! let summary = Container::empty().on_announce(|changed: &Changed<Product>, shop: &mut Shop, cx| {
//!     shop.last = match changed {
//!         Changed::Added { record, .. } | Changed::Saved { record, .. } => record.name.clone(),
//!         Changed::Deleted { key } => format!("#{key}"),
//!         _ => return,
//!     };
//!     cx.add_self();
//! });
//! ```
//!
//! # Without JavaScript
//!
//! The server writes the table whole, with or without the client (#229): its navigation, its headers and the actions
//! «Edit» and «Delete» of its rows are links (#131), which the client sends by Ajax. The toolbar, the dialogs and their
//! forms work as without the client anywhere: links and posts, after which the browser loads the page. The messages
//! that would be notifications are written into the panel, above the table.
//!
//! # Texts
//!
//! The panel's texts are the widgets' (`antilia-crud-…`, [`WidgetTextsExt`](crate::WidgetTextsExt)), and the headers'
//! and fields' the application's, as for any table and form. A record is named in its messages by what
//! [`describe`](Crud::describe) gives, «“Garden hose” was saved», or else as «the record».
//!
//! The text of a plain key in the bundle of the page's template, `antilia-crud-new-title`, is that of every panel of the
//! page. One panel's own has there the path of the part that shows it before the key (#1840); of the panel at
//! `products`:
//!
//! - `products-edit-title-antilia-crud-new-title`, `products-edit-title-antilia-crud-edit-title` and, with `describe`,
//!   `products-edit-title-antilia-crud-edit-title-record`, the titles of the dialog that edits;
//! - `products-delete-antilia-crud-delete-title`, the title of the one that deletes, and
//!   `products-delete-confirm-question-antilia-crud-delete-question`, its question, which ends in `-record` with
//!   `describe`.
//!
//! # Creating from elsewhere
//!
//! A panel that [only creates](Crud::creates_only) shows its dialog alone, without a toolbar or a table: the dialog
//! that creates a record of its type from anywhere on the page, such as from a field of another panel's form, over
//! that panel's dialog. Any component asks it to open by announcing a [`Create`] of its records' type; once it saved
//! the record, it announces [`Changed::Added`] as any panel does, which the component that asked hears to choose the
//! new record. Its element holds the form's element alone, as the other panels' do; the dialogs stack in the order
//! of the page, so it comes after the panels it opens over.
//!
//! # Paths
//!
//! The panel's parts are at `<panel>:toolbar:search`, `<panel>:toolbar:new`, `<panel>:messages`, `<panel>:table` (the
//! data table), `<panel>:edit` (the dialog), `<panel>:edit:form`, whose fields are at `<panel>:edit:form:fields:<id>`,
//! and `<panel>:delete:confirm`. The actions of the rows are the data table's events, which the panel answers. The
//! [filters](Crud::filter) are at `<panel>:filters:form`, each at `<panel>:filters:form:fields:<key>`; with
//! [facets](Crud::facet), at `<panel>:facets:form`, each at `<panel>:facets:form:filters:<key>:field`.
//! A panel that [picks](Crud::picks) has its dialog at `<panel>:pick`, and its list's parts below `<panel>:pick:list`.

use std::borrow::{Borrow, Cow};
use std::future::ready;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use bails::asset::Asset;
use bails::configure::{self, Configure};
#[cfg(doc)]
use bails::data::CrudProvider;
use bails::data::{
    Constraint, DataProvider, Faceted, Filters, GroupedProvider, Groups, Identifiable, Master, Reference, Saved,
    Searched, Versioned, Written,
};
use bails::form::{
    FeedbackPanel, Field, FormHandler, FormLimits, FormPart, FormRules, FormSubmitter, Level, SentTwice, Submitter,
    TEXT_FIELD_MAX_LENGTH, ValidationError, Validator, validate_within,
};
use bails::hooks::{EachRow, HookContext, KeptRow, Presence, RowPresence, Stage};
use bails::load::Loads;
use bails::{
    Announcement, Answer, Args, BoxFuture, Button, Child, Children, Component, ComponentExt, ComponentPath, Constant,
    Container, DataPage, EachChild, Error, ErrorKind, Event, EventContext, Form, Head, HtmlWriter, Keyed, Label, Lens,
    Link, Markup, Model, PageContext, Params, RenderContext, ResourceContext, Result, Template, Text, TextField,
    WithChildren,
};
use serde::{Deserialize, Serialize};

use crate::dialog::{Dialog, DialogSize, DialogState};
use crate::floating_panel::{FloatingPanel, Placement};
use crate::look::{self, Look, Part, WidgetLook};
use crate::table::{
    self, AntiliaTable, BIN, Column, Extras, JsonRows, Needs, PENCIL, PLUS, Reading, TableData, TableState,
    ToolbarAction,
};
use crate::{Icon, NotifyExt, assets};

mod charts;
mod facets;
mod filters;
mod grouped;
mod lookup;
mod picks;
mod records;
mod views;

pub use charts::Charting;
pub use facets::Facet;
pub use filters::ColumnFilter;
pub use lookup::Lookup;
pub use records::{NoId, ReadOnly, Records};
#[cfg(feature = "sqlx")]
pub use views::SqlViewStore;
pub use views::{MOST_LISTED, MOST_NAME, MOST_OWN, MemoryViewStore, SavedView, SavedViews, ViewStore};

#[bails::template("crud.html")]
struct CrudView;

/// The panel's style sheet, `crud.css`, this crate's own, not Advanced Widgets' (#119): the toolbar, the messages and
/// the actions.
pub(crate) static CRUD_CSS: Asset = Asset::new(
    "widgets/crud.css",
    "text/css; charset=utf-8",
    include_bytes!("crud.css"),
);

/// The panel's parts, its children.
const TOOLBAR: &str = "toolbar";
/// The search in the table's navigation, the table's child ([`Crud::in_navigation`]), and its element.
const SEARCH: &str = "crud_search";
const PREFIX: &str = "prefix";
const MESSAGES: &str = "messages";
const TABLE: &str = "table";
const EDIT: &str = "edit";
const DELETE: &str = "delete";
const EDIT_FLOATING: &str = "edit_floating";
const DELETE_FLOATING: &str = "delete_floating";
/// The parts of the panel's list, in the order it renders them.
const LIST_PARTS: [&str; 10] = [
    TOOLBAR,
    views::SAVED,
    filters::FILTERS,
    charts::VIEWS,
    facets::FACETS,
    facets::CHIPS,
    MESSAGES,
    grouped::GROUPS,
    TABLE,
    grouped::REST,
];
/// The CSS class of a panel whose form and question are floating panels.
const FLOATING_CLASS: &str = "antilia-crud-floating";

/// The form of the dialog that edits, the dialog's child, and the place of its fields, the form's.
const EDIT_FORM: &str = "form";
const FIELDS: &str = "fields";

/// The table's action in its navigation that creates a record ([`Crud::in_navigation`]).
pub const NEW_ACTION: &str = "antilia-crud-new";

/// The row's action of the data table that edits its record, and the text of its button.
pub const EDIT_ACTION: &str = "antilia-crud-edit";

/// The row's action of the data table that asks whether to delete its record, and the text of its button.
pub const DELETE_ACTION: &str = "antilia-crud-delete";

/// The CSS classes of a row's action, an icon button as Advanced Widgets' data table draws one.
const ROW_BUTTON: &str = "ant-data-table-action ant-data-table-icon-action";

/// The column of the rows' actions: its id in the server's table, its CSS class and the text of its header.
const ACTIONS: &str = "antilia-crud-actions";

/// The CSS class of the panel's element and of its data table.
const CLASS: &str = "antilia-crud";
const TABLE_CLASS: &str = "antilia-crud-table";

/// The rows a page shows when the panel is not told otherwise.
const ROWS_PER_PAGE: u64 = 25;

/// The texts of the panel's messages; those of a record that [`Crud::describe`] names end with `-record`.
const ADDED: &str = "antilia-crud-added";
const SAVED: &str = "antilia-crud-saved";
const DELETED: &str = "antilia-crud-deleted";
const CHANGED: &str = "antilia-crud-changed";
const DELETE_CHANGED: &str = "antilia-crud-delete-changed";
const TAKEN: &str = "antilia-crud-taken";
const REFUSED: &str = "antilia-crud-refused";
const REFUSED_UNIQUE: &str = "antilia-crud-refused-unique";
const REFUSED_REFERENCE: &str = "antilia-crud-refused-reference";
const REFUSED_CHECK: &str = "antilia-crud-refused-check";
const REFUSED_REQUIRED: &str = "antilia-crud-refused-required";
const DELETE_REFUSED: &str = "antilia-crud-delete-refused";
const GONE: &str = "antilia-crud-gone";
const QUESTION: &str = "antilia-crud-delete-question";
const EDIT_TITLE: &str = "antilia-crud-edit-title";
const EDIT_TITLE_RECORD: &str = "antilia-crud-edit-title-record";

/// The markup of the panel's part `id`.
fn part_markup(id: &str) -> &'static Markup {
    <CrudView<(), (), (), (), (), (), ()> as Template>::markup()
        .find(id)
        .unwrap_or_else(|| panic!("crud.html has no `{id}`"))
}

/// The text of the label of a search in a table's navigation, which only assistive technologies tell by default.
const SEARCH_LABEL: &str = "antilia-crud-search-label";
/// The CSS class of the label of a search shown ([`SearchLook::label`]), and of one only heard.
const SEARCH_CAPTION_CLASS: &str = "antilia-crud-search-caption";
const HIDDEN_CLASS: &str = "antilia-crud-hidden";

/// How a search in a table's navigation looks (#797), as Advanced Widgets' navigation shows a «Filter» with a
/// placeholder and no button: by default its label is only heard, its field has no placeholder, a button searches and
/// it comes before the paging.
#[derive(Clone, Debug)]
pub struct SearchLook {
    label: Option<Cow<'static, str>>,
    placeholder: Option<Cow<'static, str>>,
    button: bool,
    after_actions: bool,
}

impl Default for SearchLook {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchLook {
    /// The look of a search by default: the label only heard, no placeholder, a button.
    pub fn new() -> Self {
        Self {
            label: None,
            placeholder: None,
            button: true,
            after_actions: false,
        }
    }

    /// The label shown before the field, the text `key`.
    pub fn label(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.label = Some(key.into());
        self
    }

    /// The placeholder of the field, the text `key`.
    pub fn placeholder(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = Some(key.into());
        self
    }

    /// Without the button: the search runs once the user pauses typing, as Advanced Widgets' filter does, and on Enter
    /// (#787).
    pub fn without_button(mut self) -> Self {
        self.button = false;
        self
    }

    /// Shown after the table's actions, the last of them, as Advanced Widgets' CRUD panel shows it; before the paging
    /// by default.
    pub fn after_actions(mut self) -> Self {
        self.after_actions = true;
        self
    }

    pub(crate) fn is_after_actions(&self) -> bool {
        self.after_actions
    }
}

/// The value of the attribute an [`Attributed`] sets: as it is, or the text of a key.
enum AttributeValueOf {
    Plain(&'static str),
    Localized(Cow<'static, str>),
}

use AttributeValueOf::{Localized, Plain};

/// A part of the search with the attribute `name` set to `value`.
struct Attributed<C> {
    inner: C,
    name: &'static str,
    value: AttributeValueOf,
}

impl<S, C: Component<S>> Component<S> for Attributed<C> {
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        <C as Component<S>>::loadless()
    }

    fn is_loadless(&self) -> bool {
        self.inner.is_loadless()
    }

    fn handleless() -> bool {
        <C as Component<S>>::handleless()
    }

    fn is_handleless(&self) -> bool {
        self.inner.is_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let value = match &self.value {
            Plain(value) => (*value).to_owned(),
            Localized(key) => cx.text(key)?,
        };
        cx.set_attribute(self.name, &value);
        self.inner.render(markup, state, cx)
    }

    fn control_id(&self, id: String) -> String {
        self.inner.control_id(id)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.inner.form_part()
    }

    fn feedback_panel(&self) -> Option<&bails::form::FeedbackPanel> {
        self.inner.feedback_panel()
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        self.inner.on_event(event, state, cx)
    }
}

/// A part of the search left out, its button for one without it.
struct Absent;

impl<S> Component<S> for Absent {
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, _: &Markup, _: &S, _: &mut RenderContext<'_>) -> Result<()> {
        Ok(())
    }

    fn is_visible(&self, _: &S) -> bool {
        false
    }
}

/// A search in a table's navigation, before its paging: the field of `text`, which takes at most `max_chars`
/// characters, its label and its button as `look` has them, handled by `searched` with the path of the table. The
/// panel's, and a table's of its own (#542).
pub(crate) fn navigation_search<T, L, H>(text: L, max_chars: usize, look: SearchLook, searched: H) -> impl Component<T>
where
    T: Send + 'static,
    L: Lens<T, Target = String> + 'static,
    H: Fn(&mut T, &mut EventContext<'_>, &ComponentPath) + Send + Sync + 'static,
{
    let searched = Arc::new(searched);
    let caption = Attributed {
        inner: Label::new(Constant(Text::new(
            look.label.clone().unwrap_or(Cow::Borrowed(SEARCH_LABEL)),
        ))),
        name: "class",
        value: Plain(if look.label.is_some() {
            SEARCH_CAPTION_CLASS
        } else {
            HIDDEN_CLASS
        }),
    };
    let field = TextField::new(text).max_length(max_chars);
    let field: Box<dyn Component<T>> = if look.button {
        Box::new(field)
    } else {
        let searched = Arc::clone(&searched);
        Box::new(field.on_filter(
            &bails::ajax::Filter::new(),
            move |state: &mut T, cx: &mut EventContext<'_>| {
                let table = searched_table(cx);
                searched(state, cx, &table);
            },
        ))
    };
    let text: Box<dyn Component<T>> = match look.placeholder {
        Some(key) => Box::new(Attributed {
            inner: field,
            name: "placeholder",
            value: Localized(key),
        }),
        None => field,
    };
    let find: Box<dyn Component<T>> = if look.button {
        Box::new(look::dressed(
            Button::new(|_: &mut T, _: &mut EventContext<'_>| {}),
            &[Part::BUTTON],
        ))
    } else {
        Box::new(Absent)
    };
    Container::new(crud_view::Prefix {
        search: Form::new(crud_view::prefix::Search { caption, text, find })
            .independent()
            .on_submit(move |state: &mut T, cx: &mut EventContext<'_>| {
                let table = searched_table(cx);
                searched(state, cx, &table);
            }),
    })
}

/// The path of the table whose [`navigation_search`], or the field in it, handles the event.
fn searched_table(cx: &mut EventContext<'_>) -> ComponentPath {
    cx.around("search").parent().unwrap_or_default()
}

/// The element of [`navigation_search`].
pub(crate) fn navigation_search_markup() -> &'static Markup {
    part_markup(PREFIX)
}

/// The style sheet of [`navigation_search`].
pub(crate) fn navigation_search_style() -> &'static Asset {
    &CRUD_CSS
}

/// What asks the panels of `R` that [only create](Crud::creates_only) to open their dialog on a new record, announced
/// to the whole page ([`EventContext::announce`]).
pub struct Create<R>(PhantomData<fn() -> R>);

impl<R> Create<R> {
    /// The request to create an `R`.
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<R> Default for Create<R> {
    fn default() -> Self {
        Self::new()
    }
}

/// What the panel announces to the whole page once it wrote a record (#185): see
/// [What it announces](self#what-it-announces).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Changed<R: Identifiable> {
    /// A new record, as it was inserted, and the key its records gave it.
    Added {
        /// The key the records gave the new record.
        key: R::Id,
        /// The record, as the dialog's form left it.
        record: R,
    },
    /// A record, as it was updated.
    Saved {
        /// The record's key.
        key: R::Id,
        /// The record, as the dialog's form left it.
        record: R,
    },
    /// A record deleted.
    Deleted {
        /// The key of the record deleted.
        key: R::Id,
    },
}

/// What the page state keeps of a [`Crud`]: the table's page, sort and search, what the user typed into the search,
/// and the record a dialog edits or asks to delete, with the version it was read at. Never a page of rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CrudState<R, F = String> {
    table: TableState<F>,
    search: String,
    /// What the user typed or chose in the filters above the table, by the filter's key.
    #[serde(default)]
    filtering: filters::Drafts,
    /// Whether filters that fold are unfolded.
    #[serde(default)]
    unfolded: bool,
    /// The name and the choice to share typed into the form of the views (#882).
    #[serde(default)]
    naming: views::Naming,
    /// The values chosen in the facets at the side of the table, and the facets that show all their values.
    #[serde(default)]
    faceting: facets::Chosen,
    /// What the panel's chart shows, if it has one.
    #[serde(default)]
    charted: charts::Charted,
    /// The facet a panel that picks chooses the values of, while its dialog is open (#897).
    #[serde(default)]
    picking: Option<picks::Picking>,
    #[serde(default)]
    pick: DialogState,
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
    /// What [`Crud::describe`] named it as it was read.
    #[serde(default)]
    name: Option<String>,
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

impl<R, F: Default> Default for CrudState<R, F> {
    fn default() -> Self {
        Self {
            table: TableState::default(),
            search: String::new(),
            filtering: filters::Drafts::new(),
            unfolded: false,
            naming: views::Naming::default(),
            faceting: facets::Chosen::default(),
            charted: charts::Charted::default(),
            picking: None,
            pick: DialogState::default(),
            editing: None,
            deleting: None,
            edit: DialogState::default(),
            delete: DialogState::default(),
        }
    }
}

impl<R, F: Default> CrudState<R, F> {
    /// A panel at its first page, in its records' own order, without a search, and no dialog open.
    pub fn new() -> Self {
        Self::default()
    }
}

impl<R, F> CrudState<R, F> {
    /// Whether the dialog of a panel that [picks](Crud::picks) is open, which shows its rows.
    pub fn is_picking(&self) -> bool {
        self.pick.is_open()
    }

    /// The table's page, sort and search, which Bails' table and the data table of Advanced Widgets share, with the
    /// rows selected and the rows a page shows as the user chose them.
    pub fn table(&self) -> &TableState<F> {
        &self.table
    }

    /// The table's page, sort and search, to change, as to search from the page's code.
    pub fn table_mut(&mut self) -> &mut TableState<F> {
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
    ///
    /// While the panel shows its groups (#883), the rows of the group opened, those its filter keeps of it; none while
    /// none is open.
    pub async fn rows<P>(&self, records: &P, per_page: u64, cx: &PageContext<'_>) -> Result<TableData<R>>
    where
        P: Records<Row = R, Filter = F>,
        F: Searched,
    {
        match self.listed() {
            Some(table) => Reading::new().per_page(per_page).load(records, &*table, cx).await,
            None => Ok(TableData::new(Vec::new(), 0, 0, per_page)),
        }
    }

    /// The table's state whose rows the panel shows: that of the group opened while it shows its groups, `None` while
    /// none is.
    fn listed(&self) -> Option<Cow<'_, TableState<F>>>
    where
        F: Searched,
    {
        if !self.shows_groups() {
            return Some(Cow::Borrowed(&self.table));
        }
        let open = self.charted.grouped.open.as_ref()?;
        let filter = self.table.filter().narrowed(&open.by, &open.criterion)?;
        let mut table = self.table.clone();
        let page = table.page();
        table.set_filter(filter);
        table.set_page(page);
        Some(Cow::Owned(table))
    }

    /// What the event sent to `target` needs of the rows before its handler runs, for
    /// [`DataPage::load_for_event`] (#1678), `path` being the path of the panel and
    /// `per_page` as [`rows`](Self::rows) takes it: nothing for the panel's search, its
    /// [filters](Crud::filter), its tabs and the forms that choose what its chart and its groups group by (its groups
    /// need not be read either, #1806), and for its table's own events what [`Reading::load_for_event`] says, with the
    /// same care for the page's handlers, that of [`Crud::on_search`] too. `None` for any other event: the rows are to
    /// be loaded, as `rows` does.
    pub async fn rows_for_event<P>(
        &self,
        records: &P,
        per_page: u64,
        path: &str,
        target: &ComponentPath,
        cx: &PageContext<'_>,
    ) -> Result<Option<TableData<R>>>
    where
        P: Records<Row = R, Filter = F>,
        F: Searched,
    {
        let reading = Reading::new().per_page(per_page);
        self.rows_for_event_with(records, &reading, path, target, cx).await
    }

    /// The same as [`rows_for_event`](Self::rows_for_event), for a panel whose rows the page reads with `reading`, one
    /// of its own as an [infinite](Reading::infinite) one, in place of [`rows`](Self::rows) (#1728).
    pub async fn rows_for_event_with<P>(
        &self,
        records: &P,
        reading: &Reading,
        path: &str,
        target: &ComponentPath,
        cx: &PageContext<'_>,
    ) -> Result<Option<TableData<R>>>
    where
        P: Records<Row = R, Filter = F>,
        F: Searched,
    {
        let count = match needs(path, target, cx) {
            Needs::Nothing => None,
            Needs::Count => match self.listed() {
                Some(table) => Some(records.count(table.filter(), cx).await?),
                None => Some(0),
            },
            Needs::Rows => return Ok(None),
        };
        Ok(Some(reading.without_rows(&self.table, count)))
    }

    /// What an event needs of the rows of a detail panel, which [`detail_rows`](Self::detail_rows) reads, as
    /// [`rows_for_event`](Self::rows_for_event) says it of another's (#1678).
    #[allow(clippy::too_many_arguments)]
    pub async fn detail_rows_for_event<P, M>(
        &self,
        records: &P,
        per_page: u64,
        master: &M,
        key: Option<&<M::Row as Keyed>::Key>,
        path: &str,
        target: &ComponentPath,
        cx: &PageContext<'_>,
    ) -> Result<Option<TableData<R>>>
    where
        P: Records<Row = R, Filter = F>,
        F: Searched,
        M: DataProvider<Row: Identifiable>,
    {
        if needs(path, target, cx) != Needs::Count {
            return self.rows_for_event(records, per_page, path, target, cx).await;
        }
        let master = match key {
            Some(key) => Master::check(master, key, cx).await?,
            None => None,
        };
        match master {
            Some(master) => {
                self.rows_for_event(records, per_page, path, target, &master.context(cx))
                    .await
            }
            None => Ok(Some(TableData::new(Vec::new(), 0, 0, per_page))),
        }
    }

    /// Reads the rows of a detail panel ([`Crud::detail_of`]) as [`rows`](Self::rows) does, in the context of the row
    /// of `master` whose id is `key` (#888): none while `key` is `None` or `master` gives no such row.
    pub async fn detail_rows<P, M>(
        &self,
        records: &P,
        per_page: u64,
        master: &M,
        key: Option<&<M::Row as Keyed>::Key>,
        cx: &PageContext<'_>,
    ) -> Result<TableData<R>>
    where
        P: Records<Row = R, Filter = F>,
        F: Searched,
        M: DataProvider<Row: Identifiable>,
    {
        let master = match key {
            Some(key) => Master::check(master, key, cx).await?,
            None => None,
        };
        match master {
            Some(master) => self.rows(records, per_page, &master.context(cx)).await,
            None => Ok(TableData::new(Vec::new(), 0, 0, per_page)),
        }
    }

    /// Reads the groups of a detail panel's chart or groups of rows, as [`groups`](Self::groups) does another's, of the
    /// records of the master `key` [`detail_rows`](Self::detail_rows) lists; none without a master.
    pub async fn detail_groups<P, M>(
        &self,
        records: &P,
        master: &M,
        key: Option<&<M::Row as Keyed>::Key>,
        cx: &PageContext<'_>,
    ) -> Result<Groups>
    where
        P: GroupedProvider<Filter = F>,
        F: Send + Sync,
        M: DataProvider<Row: Identifiable>,
    {
        let master = match key {
            Some(key) if self.shows_chart() || self.shows_groups() => Master::check(master, key, cx).await?,
            _ => None,
        };
        match master {
            Some(master) => self.groups(records, &master.context(cx)).await,
            None => Ok(Groups::default()),
        }
    }

    /// Opens the dialog on the record of `records` whose id is `id`, as a row's «Edit» does, from the page's
    /// [`init`](bails::Page::init) or [`load`](bails::DataPage::load), as for the page a link to a record shows
    /// ([`Crud::link_to`], #888): `false`, the dialog closed, when `records` give the user no such record.
    pub async fn open<P>(&mut self, records: &P, id: &P::Id, cx: &PageContext<'_>) -> Result<bool>
    where
        P: Records<Row = R>,
    {
        let Some(Versioned { record, version }) = records.find_record(id, cx).await? else {
            return Ok(false);
        };
        self.deleting = None;
        self.delete = DialogState::default();
        self.editing = Some(Editing {
            key: Some(id.to_string()),
            version,
            name: None,
            draft: record,
        });
        self.edit = DialogState::shown();
        Ok(true)
    }
}

/// A part of the panel's state, through the panel's lens.
struct Within<T, R, F, X: ?Sized> {
    state: Arc<dyn Lens<T, Target = CrudState<R, F>>>,
    get: fn(&CrudState<R, F>) -> Option<&X>,
    get_mut: fn(&mut CrudState<R, F>) -> Option<&mut X>,
}

impl<T, R, F, X: ?Sized> Within<T, R, F, X> {
    fn new(
        state: &Arc<dyn Lens<T, Target = CrudState<R, F>>>,
        get: fn(&CrudState<R, F>) -> Option<&X>,
        get_mut: fn(&mut CrudState<R, F>) -> Option<&mut X>,
    ) -> Self {
        Self {
            state: Arc::clone(state),
            get,
            get_mut,
        }
    }
}

impl<T, R, F, X: ?Sized> Clone for Within<T, R, F, X> {
    fn clone(&self) -> Self {
        Self {
            state: Arc::clone(&self.state),
            get: self.get,
            get_mut: self.get_mut,
        }
    }
}

impl<T, R: 'static, F: 'static, X: ?Sized> Lens<T> for Within<T, R, F, X> {
    type Target = X;

    fn get<'s>(&self, state: &'s T) -> Option<&'s X> {
        self.state.get(state).and_then(self.get)
    }

    fn get_mut<'s>(&self, state: &'s mut T) -> Option<&'s mut X> {
        self.state.get_mut(state).and_then(self.get_mut)
    }
}

/// The lens of the table's state.
fn table_state<T, R, F>(state: &Arc<dyn Lens<T, Target = CrudState<R, F>>>) -> Within<T, R, F, TableState<F>> {
    Within::new(state, |crud| Some(&crud.table), |crud| Some(&mut crud.table))
}

/// The function that gives the rows the page loaded.
type RowsOf<T, R> = dyn for<'s> Fn(&'s T) -> &'s TableData<R> + Send + Sync;

/// Where the floating panels show.
type PlacementOf<T> = dyn Fn(&T) -> Placement + Send + Sync;

/// What runs when a row's «Edit» opens its record.
type EditOf<T, R> = dyn Fn(&mut T, &R, &mut EventContext<'_>) + Send + Sync;

/// What runs once the panel's search changed its table's filter ([`Crud::on_search`]).
type SearchedOf<T> = dyn Fn(&mut T, &mut EventContext<'_>) + Send + Sync;

/// What runs once the record's form checked its input as the user typed ([`Crud::validating`]).
type ValidatedOf<T> = dyn Fn(&mut T, &mut EventContext<'_>) + Send + Sync;

/// Fills a new record from the page's state ([`Crud::on_new`]), set once, after the panel's parts that open it.
type NewOf<T, R> = OnceLock<Box<dyn Fn(&T, &mut R) + Send + Sync>>;

/// Makes the part of the panel's views (#882).
type ViewsOf<T> = dyn Fn() -> Box<dyn Component<T>> + Send + Sync;

/// What names a record in the panel's messages.
type Describe<R> = dyn Fn(&R) -> String + Send + Sync;

/// Reads the id of the master's row of a detail panel from the page's state: none while the state holds none.
type MasterOf<T> = dyn Fn(&T) -> Option<MasterKey> + Send + Sync;

/// Checks the id of a master's row with the master's records.
type CheckMaster = dyn for<'a> Fn(PageContext<'a>) -> BoxFuture<'a, Result<Option<Master>>> + Send + Sync;

/// The id of the master's row a detail panel's state holds, equal to another by the id it shows (#1003).
#[derive(Clone)]
struct MasterKey {
    shown: String,
    check: Arc<CheckMaster>,
}

impl PartialEq for MasterKey {
    fn eq(&self, other: &Self) -> bool {
        self.shown == other.shown
    }
}

impl Eq for MasterKey {}

impl std::hash::Hash for MasterKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.shown.hash(state);
    }
}

impl MasterKey {
    /// The master's row, when the master's records give it.
    async fn check(&self, cx: PageContext<'_>) -> Result<Option<Master>> {
        (self.check)(cx).await
    }

    /// The master's row of `key`, read from a detail's state: `Some(None)` for a panel that is no detail, and `None`
    /// for a detail without its master's row.
    async fn checked(key: Option<Option<&Self>>, cx: PageContext<'_>) -> Result<Option<Option<Master>>> {
        match key {
            None => Ok(Some(None)),
            Some(None) => Ok(None),
            Some(Some(key)) => Ok(key.check(cx).await?.map(Some)),
        }
    }
}

/// The master's row `master` reads from `state`, checked: none without it.
async fn master_row<T: ?Sized>(master: &MasterOf<T>, state: &T, cx: PageContext<'_>) -> Result<Option<Master>> {
    match master(state) {
        Some(key) => key.check(cx).await,
        None => Ok(None),
    }
}

/// The context `cx`, within the row of `master` when there is one.
fn within<'p>(master: &'p Option<Master>, cx: PageContext<'p>) -> PageContext<'p> {
    match master {
        Some(master) => master.context(&cx),
        None => cx,
    }
}

/// `rows` as the function the data table takes.
fn rows_of<T, R>(rows: &Arc<RowsOf<T, R>>) -> impl for<'s> Fn(&'s T) -> &'s TableData<R> + Send + Sync + 'static
where
    T: 'static,
    R: 'static,
{
    let rows = Arc::clone(rows);
    move |state| rows(state)
}

/// The CRUD panel: see the [module](self).
pub struct Crud<T, P: Records, K = ()> {
    panel: Panel<T, P>,
    /// The type of its parts, which the `#[template]` macro checks.
    parts: PhantomData<fn() -> K>,
}

/// The parts of a panel's element, whatever struct holds them.
type AnyParts<R> = dyn EachChild<dyn CrudPart<R>> + Send + Sync;

/// What a [`Crud`] is, without the type of its parts, so that a program compiles it once for its records and the state
/// rather than for each struct of columns and fields (#1256).
struct Panel<T, P: Records> {
    records: P,
    state: Arc<dyn Lens<T, Target = CrudState<P::Row, P::Filter>>>,
    rows: Arc<RowsOf<T, P::Row>>,
    draft: Within<T, P::Row, P::Filter, P::Row>,
    table: AntiliaTable<T, P::Row, P::Filter, PartColumns<P::Row>>,
    parts: Arc<AnyParts<P::Row>>,
    per_page: u64,
    in_navigation: bool,
    search_look: SearchLook,
    filtering: Option<filters::Filtering<P::Filter>>,
    viewing: Option<Arc<ViewsOf<T>>>,
    faceting: Option<FacetingOf<T>>,
    chart: Option<charts::ChartParts<T>>,
    creates_only: bool,
    picks: Option<picks::Picker<P::Row>>,
    key_fields: Vec<&'static str>,
    actions_after: Option<&'static str>,
    own_last: bool,
    row_actions: Vec<&'static str>,
    icons: Vec<(&'static str, Icon)>,
    on_edit: Option<Box<EditOf<T, P::Row>>>,
    on_search: Option<Arc<SearchedOf<T>>>,
    on_new: Arc<NewOf<T, P::Row>>,
    size: Option<DialogSize>,
    confirm_discard: bool,
    floating: Option<Arc<PlacementOf<T>>>,
    describe: Option<Arc<Describe<P::Row>>>,
    validators: Vec<Box<dyn Validator<P::Row>>>,
    validating: Option<Box<ValidatedOf<T>>>,
    look: Arc<WidgetLook<T>>,
    master: Option<Arc<MasterOf<T>>>,
    permits: Arc<Permits>,
    permits_record: Option<Arc<PermitsRecord<P::Row>>>,
}

/// What a panel asks before it edits or deletes one record ([`Crud::permits_record`]).
type PermitsRecord<R> = dyn Fn(Write, &R) -> bool + Send + Sync;

/// What a panel asks before it creates, edits or deletes a record ([`Crud::permits`]).
type Permits = dyn Fn(Write) -> bool + Send + Sync;

/// A write of a panel's record, which the application may [permit](Crud::permits) or not, for the request being
/// answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Write {
    /// A new record: «New», and saving it.
    Create,
    /// A record edited: its row's «Edit», and saving it.
    Edit,
    /// A record deleted: its row's «Delete», and the dialog's confirmation.
    Delete,
}

impl<T, P> Crud<T, P>
where
    T: 'static,
    P: Records<Filter: Searched> + Clone + 'static,
{
    /// A panel of `records`, which keeps what it shows in the [`CrudState`] `state` points at, and shows the rows
    /// `rows` reads from the tree's state, those the page's [`load`](bails::DataPage::load) read with
    /// [`CrudState::rows`]: `|page: &View| &page.data().products`. Ten rows a page; no columns and no form yet.
    pub fn new<L, G>(records: P, state: L, rows: G) -> Self
    where
        L: Lens<T, Target = CrudState<P::Row, P::Filter>> + 'static,
        G: for<'s> Fn(&'s T) -> &'s TableData<P::Row> + Send + Sync + 'static,
    {
        let state: Arc<dyn Lens<T, Target = CrudState<P::Row, P::Filter>>> = Arc::new(state);
        let rows: Arc<RowsOf<T, P::Row>> = Arc::new(rows);
        let parts: Arc<AnyParts<P::Row>> = Arc::new(());
        let table = AntiliaTable::new(table_state(&state), rows_of(&rows)).columns(PartColumns(Arc::clone(&parts)));
        let draft = Within::new(
            &state,
            |crud| crud.editing.as_ref().map(|editing| &editing.draft),
            |crud| crud.editing.as_mut().map(|editing| &mut editing.draft),
        );
        Self {
            panel: Panel {
                records,
                state,
                rows,
                draft,
                table,
                parts,
                per_page: ROWS_PER_PAGE,
                in_navigation: false,
                search_look: SearchLook::new(),
                filtering: None,
                viewing: None,
                faceting: None,
                chart: None,
                creates_only: false,
                picks: None,
                key_fields: Vec::new(),
                actions_after: None,
                own_last: false,
                row_actions: Vec::new(),
                icons: vec![(EDIT_ACTION, PENCIL), (DELETE_ACTION, BIN)],
                on_edit: None,
                on_search: None,
                on_new: Arc::new(OnceLock::new()),
                size: None,
                confirm_discard: false,
                floating: None,
                describe: None,
                validators: Vec::new(),
                validating: None,
                look: Arc::new(WidgetLook::default()),
                master: None,
                permits: Arc::new(|_| true),
                permits_record: None,
            },
            parts: PhantomData,
        }
    }
}

impl<T, P, K> Crud<T, P, K>
where
    P: Records<Filter = Filters>,
{
    /// The same panel, with `filter` above its table, after the filters it has, in place of one of the same key. A
    /// form of them shows above the table, which works without JavaScript: sent, it writes each filter's criterion
    /// into the table's [`Filters`], under the filter's key, and the table shows the records they keep from its first
    /// page. A panel with [facets](Self::facet) shows them among its facets instead, a group each (#896).
    pub fn filter(mut self, filter: ColumnFilter) -> Self {
        self.panel
            .filtering
            .get_or_insert_with(|| filters::Filtering::new(|filters| filters))
            .push(filter);
        self
    }

    /// The same panel, whose filters above the table fold under a title that tells how many are applied (#980):
    /// folded until the user opens them, as the panel's state keeps. A panel with [facets](Self::facet) shows its
    /// filters among them, whatever this says.
    pub fn collapsible_filters(mut self) -> Self {
        self.panel
            .filtering
            .get_or_insert_with(|| filters::Filtering::new(|filters| filters))
            .fold();
        self
    }

    /// The same panel, with the views of `views` above its table (#882): a link to each the user sees, which shows
    /// its search, filters, sort and columns, and a form that saves what the panel shows as one of the user's, shared
    /// or not. A view shows only what its reader could choose in the panel: the criteria its records take, through
    /// their scope.
    pub fn views(mut self, views: SavedViews) -> Self
    where
        T: Send + Sync + 'static,
        P: Clone + 'static,
        P::Row: Send + Sync + 'static,
    {
        let viewing = views::Viewing::new(views);
        let records = self.panel.records.clone();
        let state = Arc::clone(&self.panel.state);
        self.panel.viewing = Some(Arc::new(move || Box::new(viewing.part(&records, &state))));
        self
    }
}

impl<T, P, K> Crud<T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter = Filters> + Faceted + Clone + 'static,
    P::Row: Send + Sync + 'static,
{
    /// The same panel, with `facet` among the facets at the side of its table, after those it has, in place of one of
    /// the same key (#875). Each facet is a group of check boxes, a value each, with how many records hold it, which
    /// the records count on the server under the table's filters and search, but for the facet's own criterion. A
    /// tick writes the facet's criterion into the table's [`Filters`], under its key, by Ajax, or with the form's
    /// button without JavaScript; the values chosen show as chips above the table. A key is either a facet's or a
    /// [`filter`](Self::filter)'s, not both.
    pub fn facet(mut self, facet: Facet) -> Self {
        let state = Arc::clone(&self.panel.state);
        let records = self.panel.records.clone();
        self.panel
            .faceting
            .get_or_insert_with(|| FacetingOf {
                faceting: facets::Faceting::new(records),
                parts: Box::new({
                    let state = Arc::clone(&state);
                    move |faceting: &facets::Faceting,
                          filters: &Arc<Vec<ColumnFilter>>,
                          master: &Option<Arc<MasterOf<T>>>| {
                        (
                            Box::new(faceting.part(&state, filters, master)) as Box<dyn Component<T>>,
                            Box::new(faceting.chips(&state, filters, master)) as Box<dyn Component<T>>,
                        )
                    }
                }),
                picked: Box::new(
                    move |faceting: &facets::Faceting, announcement: &mut Announcement<'_, T>| {
                        faceting.hear_picked(&*state, announcement);
                    },
                ),
            })
            .faceting
            .push(facet);
        self
    }
}

impl<T, P, K> Crud<T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter = Filters>,
    P::Row: Send + Sync + 'static,
{
    /// The same panel, with the tabs Table and Chart over the records its search and filters keep (#881): the chart
    /// groups them by a column of `charting`, as the user chooses it, and draws the groups `groups` reads from the
    /// tree's state, those the page's [`load`](bails::DataPage::load) read with [`CrudState::groups`]:
    /// `|page: &View| &page.data().product_groups`. A click on a bar shows the table, filtered to its group.
    pub fn chart<G>(mut self, charting: Charting, groups: G) -> Self
    where
        G: for<'s> Fn(&'s T) -> &'s bails::data::Groups + Send + Sync + 'static,
    {
        let groups: Arc<charts::GroupsOf<T>> = Arc::new(groups);
        let loaded = Arc::clone(&groups);
        let state = Arc::clone(&self.panel.state);
        let narrow = move |tree: &mut T, key: &str, cx: &mut EventContext<'_>| -> Result<()> {
            let found = state.get(tree).and_then(|crud| {
                let grouping = crud.charted.grouping.as_ref()?;
                let (by, criterion, label) = charts::narrowed(loaded(tree), grouping, key)?;
                Some((by.to_owned(), criterion.clone(), label.map(str::to_owned)))
            });
            let (Some((by, criterion, label)), Some(crud)) = (found, state.get_mut(tree)) else {
                return Ok(());
            };
            let mut filter = crud.table.filter().clone();
            filter.set(&by, Some(criterion.clone()));
            crud.table.set_filter(filter);
            crud.faceting.choose(&by, &criterion);
            crud.filtering
                .insert(by, filters::draft_of(&criterion, label.as_deref()));
            crud.charted.shown = charts::Shown::Table;
            let crud = cx.around(TABLE);
            charts::shown_again(cx, &crud);
            Ok(())
        };
        let rows = self.panel.chart.as_ref().is_some_and(|chart| chart.rows);
        self.panel.chart = Some(charts::ChartParts {
            charting: Arc::new(charting),
            groups,
            narrow: Arc::new(narrow),
            charts: true,
            rows,
        });
        self
    }

    /// The same panel, with the tabs Table and Groups over the records its search and filters keep (#883), and Chart
    /// if it has [one](Self::chart), whose `charting` and `groups` these take the place of: the groups show the
    /// records grouped by a column of `charting`, as the user chooses it, those `groups` reads from the tree's state,
    /// as the page's [`load`](bails::DataPage::load) read them with [`CrudState::groups`]. Each shows its count of
    /// rows and the sums of the numbers of `charting`; opening one shows its rows in the panel's table, which the
    /// page's `load` reads with [`CrudState::rows`], paged by the records.
    pub fn grouped<G>(mut self, charting: Charting, groups: G) -> Self
    where
        G: for<'s> Fn(&'s T) -> &'s bails::data::Groups + Send + Sync + 'static,
    {
        let charts = self.panel.chart.as_ref().is_some_and(|chart| chart.charts);
        self = self.chart(charting, groups);
        if let Some(chart) = &mut self.panel.chart {
            chart.charts = charts;
            chart.rows = true;
        }
        self
    }
}

/// Builds the two parts of a panel's facets: the form at the side of the table and the chips above it.
type FacetParts<T> =
    dyn Fn(&facets::Faceting, &Arc<Vec<ColumnFilter>>, &Option<Arc<MasterOf<T>>>) -> Parts<T> + Send + Sync;

/// The form of a panel's facets and their chips.
type Parts<T> = (Box<dyn Component<T>>, Box<dyn Component<T>>);

/// Hears the values a picker chose for a panel's facets (#897).
type HearPicked<T> = dyn Fn(&facets::Faceting, &mut Announcement<'_, T>) + Send + Sync;

/// The facets of a panel, and how it builds their parts.
struct FacetingOf<T> {
    faceting: facets::Faceting,
    parts: Box<FacetParts<T>>,
    picked: Box<HearPicked<T>>,
}

impl<T> FacetingOf<T> {
    /// The parts, the panel's `filters` among the facets, unless there is no facet; a detail's counted within the row
    /// of its `master` (#1003).
    fn parts<F>(&self, filters: Option<&filters::Filtering<F>>, master: &Option<Arc<MasterOf<T>>>) -> Option<Parts<T>> {
        let none = Arc::new(Vec::new());
        let filters = filters.map_or(&none, filters::Filtering::columns);
        (!self.faceting.is_empty()).then(|| (self.parts)(&self.faceting, filters, master))
    }

    fn is_empty(&self) -> bool {
        self.faceting.is_empty()
    }
}

impl<T, P: Records, K> Crud<T, P, K> {
    /// The same panel, with the parts of its element: the struct that the `#[template]` macro writes for it, with
    /// the [`Columns`] of the table at its element `columns` and the form's fields at its element `form`, in a
    /// [`Container`] or [`Fields`].
    pub fn with_children<E>(self, parts: E) -> Crud<T, P, E>
    where
        E: EachChild<dyn CrudPart<P::Row>> + Send + Sync + 'static,
        P::Row: 'static,
    {
        let parts: Arc<AnyParts<P::Row>> = Arc::new(parts);
        let mut panel = self.panel;
        panel.table = panel.table.columns(PartColumns(Arc::clone(&parts)));
        panel.parts = parts;
        Crud {
            panel,
            parts: PhantomData,
        }
    }

    /// Shows `rows` rows a page, at least one: as many as the page's `load` reads with [`CrudState::rows`].
    pub fn rows_per_page(mut self, rows: u64) -> Self {
        self.panel.per_page = rows.max(1);
        self
    }

    /// The same panel, a detail of `master`'s records (#888): it lists, opens, saves and deletes its records only in a
    /// context that holds the row of `master` whose id `key` reads from the page's state, as the row the user opened
    /// in the master's panel, once `master` gives it ([`Master::check`]). Its records read that id with
    /// [`Master::key`], as the value of their scope: `SqlCrud::scope("customer_id", Master::key::<i64>)`. While
    /// `key` reads none, or `master` gives no such row, the panel opens nothing and saves nothing, and its records are
    /// not read; the page's [`load`](bails::DataPage::load) reads its rows with [`CrudState::detail_rows`].
    /// Its [JSON rows](Self::json_rows), exports and [facets](Self::facet)' counts are read in the same context, from
    /// the key the request's state holds: none without the master's row.
    pub fn detail_of<M, G>(mut self, master: M, key: G) -> Self
    where
        M: DataProvider<Row: Identifiable> + Clone + Send + Sync + 'static,
        G: Fn(&T) -> Option<<M::Row as Keyed>::Key> + Send + Sync + 'static,
    {
        let check: Arc<MasterOf<T>> = Arc::new(move |state: &T| {
            let key = key(state)?;
            let master = master.clone();
            Some(MasterKey {
                shown: key.to_string(),
                check: Arc::new(move |cx: PageContext<'_>| {
                    let master = master.clone();
                    let key = key.clone();
                    Box::pin(async move { Master::check(&master, &key, &cx).await })
                }),
            })
        });
        self.panel.master = Some(check);
        self
    }

    /// Makes the cells' elements that send the row's action `action` links to the record the row's [`Reference`]
    /// points at (#888): a click sends the browser to page `G` with the parameters `to` gives for its id, a page that
    /// opens it, as with [`CrudState::open`]. Nothing for a row whose `reference` gives none. A cell writes it as
    /// `<a data-dt-action="customer">{{customer.label}}</a>`; the URL is the application's, never one of the row's.
    pub fn link_to<G, I, F, U>(mut self, action: &'static str, reference: F, to: U) -> Self
    where
        G: DataPage,
        F: Fn(&P::Row) -> Option<&Reference<I>> + Send + Sync + 'static,
        U: Fn(&I) -> G::Params + Send + Sync + 'static,
    {
        self.panel.table = self.panel.table.action(action, move |_, row, cx| {
            if let Some(reference) = reference(row)
                && let Err(error) = cx.redirect::<G>(to(&reference.id))
            {
                tracing::error!(%error, action, "the link of a CRUD panel's row goes nowhere");
            }
        });
        self
    }

    /// Names a record in the panel's messages and in the question before deleting it with what `describe` gives,
    /// such as its name.
    pub fn describe(mut self, describe: impl Fn(&P::Row) -> String + Send + Sync + 'static) -> Self {
        self.panel.describe = Some(Arc::new(describe));
        self
    }

    /// Checks the record with `validator` once the form's fields wrote their input into it, before it is saved. Its
    /// error is about the form, or about the field its [`at`](ValidationError::at) names from the form's element:
    /// `.at("price")`.
    pub fn validator(mut self, validator: impl Validator<P::Row> + 'static) -> Self {
        self.panel.validators.push(Box::new(validator));
        self
    }

    /// Checks the record's fields and the panel's [validators](Self::validator) at each pause in the user's typing,
    /// without writing the record, then runs `handler`, whose path is the form's, as [`Form::validating`].
    pub fn validating(mut self, handler: impl Fn(&mut T, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.panel.validating = Some(Box::new(handler));
        self
    }

    /// The same panel, whose parts take the classes of the look `look` gives from the page's state, as those of the
    /// widgets inside the element of a [`Styled`](crate::Styled) one: its buttons, its table, and
    /// its dialogs' frames, to which it gives it; `btn btn-primary` for «New» in Bootstrap's. They take [the look
    /// around it](Look::around) without it (#301). The headers, bodies and footers of its dialogs keep Antilia's
    /// classes.
    pub fn look(mut self, look: impl Model<T, Value = Look> + 'static) -> Self
    where
        T: 'static,
    {
        self.panel.look = Arc::new(WidgetLook::of(look));
        self
    }

    /// The panel's rows as JSON (#455), which the data table module of Advanced Widgets fills, and fetches from the
    /// panel's records, as [`AntiliaTable::json_rows`] says, a page of them as many as
    /// [`rows_per_page`](Self::rows_per_page), set before, says; `configure` makes the module fetch them again
    /// ([`JsonRows::poll`]) or the first time ([`JsonRows::lazy`]).
    pub fn json_rows<C>(mut self, configure: C) -> Self
    where
        P: Records<Filter: Searched> + Clone + 'static,
        C: FnOnce(JsonRows<P>) -> JsonRows<P>,
    {
        let rows = configure(JsonRows::new(
            Reading::new().per_page(self.panel.per_page),
            self.panel.records.clone(),
        ));
        self.panel.table = self.panel.table.json_rows(rows);
        self
    }

    /// The panel's table as `configure` makes it: with the rows a page shows chosen by the user, its navigation at the
    /// bottom, its rows selected, as [`AntiliaTable`]'s builders do.
    pub fn table<C>(mut self, configure: C) -> Self
    where
        C: FnOnce(
            AntiliaTable<T, P::Row, P::Filter, PartColumns<P::Row>>,
        ) -> AntiliaTable<T, P::Row, P::Filter, PartColumns<P::Row>>,
    {
        self.panel.table = configure(self.panel.table);
        self
    }

    /// A row's action of the application's after «Edit» and «Delete», a button of `icon` whose title and accessible
    /// name are the text `action`, run as [`AntiliaTable::action`] runs it.
    ///
    /// # Panics
    ///
    /// As [`AntiliaTable::action`].
    pub fn row_action<H>(mut self, action: &'static str, icon: Icon, handler: H) -> Self
    where
        H: Fn(&mut T, &P::Row, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.panel.table = self.panel.table.action(action, handler);
        self.panel.row_actions.retain(|other| *other != action);
        self.panel.row_actions.push(action);
        self.panel.icons.retain(|(other, _)| *other != action);
        self.panel.icons.push((action, icon));
        self
    }

    /// Shows the column of the rows' actions right after the column `column` of the table's HTML, as Advanced
    /// Widgets' demo shows it after the rows' numbers; first when that column is hidden. Last by default.
    pub fn actions_after(mut self, column: &'static str) -> Self {
        self.panel.actions_after = Some(column);
        self
    }

    /// Runs `handler` with the record a row's «Edit» opens, as it was read, once its dialog opens.
    pub fn on_edit<H>(mut self, handler: H) -> Self
    where
        H: Fn(&mut T, &P::Row, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.panel.on_edit = Some(Box::new(handler));
        self
    }

    /// Runs `handler` once the panel's search, in its toolbar or in its [navigation](Self::in_navigation), changed
    /// the table's filter, with and without JavaScript: to show again what the page counts of the records found.
    pub fn on_search<H>(mut self, handler: H) -> Self
    where
        H: Fn(&mut T, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.panel.on_search = Some(Arc::new(handler));
        self
    }

    /// Fills each new record the dialog opens on, which starts as its type's default, from the page's state `T`: as a
    /// detail's ([`detail_of`](Self::detail_of)) reference to the row of its master, which its records' scope checks.
    ///
    /// # Panics
    ///
    /// When the panel already has one: a mistake of the code.
    pub fn on_new(self, fill: impl Fn(&T, &mut P::Row) + Send + Sync + 'static) -> Self {
        assert!(
            self.panel.on_new.set(Box::new(fill)).is_ok(),
            "the panel fills its new records once"
        );
        self
    }

    /// The same panel, showing only its dialog, which opens on a new record when a [`Create`] of its records' type is
    /// announced: see [Creating from elsewhere](self#creating-from-elsewhere). Its rows are not shown.
    pub fn creates_only(mut self) -> Self {
        self.panel.creates_only = true;
        self
    }

    /// The same panel, which creates, edits or deletes a record only when `permits` says so for the request being
    /// answered (a role's rights, say, which it reads through [`bails::current`]): without the right it shows no «New»
    /// and no row's «Edit» or «Delete», and refuses the events that would write. All are permitted by default. A panel
    /// that permits neither to create nor to edit needs no element and no component for the form's fields.
    pub fn permits(mut self, permits: impl Fn(Write) -> bool + Send + Sync + 'static) -> Self {
        self.panel.permits = Arc::new(permits);
        self
    }

    /// The same panel, which edits or deletes a record only when `permits` says so of it, for the request being answered,
    /// besides what [`permits`](Self::permits) says of all (#1834): the row of another shows no «Edit» or no «Delete»,
    /// and the events that would open its dialog, save it or delete it are refused. It is asked of the record as the
    /// records hold it, read again before a save or a delete, never as the form changed it, and not of a new one.
    ///
    /// ```
    /// # use antilia_widgets::crud::{Crud, Records, Write};
    /// # struct User { id: u64, is_admin: bool }
    /// # fn signed_in() -> Option<u64> { None }
    /// # fn users<T: 'static, P: Records<Row = User>>(crud: Crud<T, P>) -> Crud<T, P> {
    /// crud.permits_record(|write, user: &User| match write {
    ///     Write::Delete => !user.is_admin && signed_in() != Some(user.id),
    ///     _ => !user.is_admin,
    /// })
    /// # }
    /// ```
    pub fn permits_record(mut self, permits: impl Fn(Write, &P::Row) -> bool + Send + Sync + 'static) -> Self
    where
        P::Row: 'static,
    {
        let permits: Arc<PermitsRecord<P::Row>> = Arc::new(permits);
        let of_row = Arc::clone(&permits);
        self.panel.table = self.panel.table.withhold(move |row: &P::Row, mut actions| {
            for act in [Act::Edit, Act::Delete] {
                if !of_row(act.write(), row) {
                    actions = actions.hide(act.action());
                }
            }
            actions
        });
        self.panel.permits_record = Some(permits);
        self
    }

    /// The form's fields `ids` write the key of the record, for records whose key the user writes: they take input on a
    /// new record and are disabled on one edited.
    pub fn key_fields(mut self, ids: impl IntoIterator<Item = &'static str>) -> Self {
        self.panel.key_fields = ids.into_iter().collect();
        self
    }

    /// The size of the dialog that edits a record, which fits its form by default.
    pub fn dialog_size(mut self, size: DialogSize) -> Self {
        self.panel.size = Some(size);
        self
    }

    /// The dialog that edits a record asks before it closes over changes, as [`Dialog::confirm_discard`] does (#1026);
    /// a [floating](Self::floating) panel does not, but Escape leaves it open over changes.
    ///
    /// The browser sees the changes of the form's fields alone. It misses what an event changed in the record without
    /// one, as an «Add a line» does to a list, until an element among the fields says so with `data-modified="true"`
    /// (#1840).
    pub fn confirm_discard(mut self) -> Self {
        self.panel.confirm_discard = true;
        self
    }

    /// The form and the question in [`FloatingPanel`]s where `placement` reads from the page state, instead of dialogs.
    pub fn floating(mut self, placement: impl Fn(&T) -> Placement + Send + Sync + 'static) -> Self {
        self.panel.floating = Some(Arc::new(placement));
        self
    }
}

impl<T, P: Records> Panel<T, P> {
    /// The panel's state in `state`; an internal error when the lens points at nothing.
    fn crud<'s>(&self, state: &'s T) -> Result<&'s CrudState<P::Row, P::Filter>> {
        self.state.get(state).ok_or_else(missing_state)
    }

    /// The panel's state in `state`, to change; an internal error when the lens points at nothing.
    fn crud_mut<'s>(&self, state: &'s mut T) -> Result<&'s mut CrudState<P::Row, P::Filter>> {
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

/// The columns of a panel's table, its parts', which [`Crud::table`] gives its [`AntiliaTable`] with.
pub struct PartColumns<R>(Arc<AnyParts<R>>);

impl<R: 'static> EachChild<Column<R>> for PartColumns<R> {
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
    /// The columns' element; none in a panel that only creates.
    columns: Option<&'m Markup>,
    /// The form's element and its fields; none in a panel whose records it only lists, or that only deletes (#1838).
    form: Option<(&'m Markup, &'s dyn Component<R>)>,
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

impl Act {
    /// The name of the row's action.
    fn action(self) -> &'static str {
        match self {
            Self::Edit => EDIT_ACTION,
            Self::Delete => DELETE_ACTION,
        }
    }

    /// The write the action leads to.
    fn write(self) -> Write {
        match self {
            Self::Edit => Write::Edit,
            Self::Delete => Write::Delete,
        }
    }
}

/// The error of an event that would write what the application does not [permit](Crud::permits).
fn not_permitted() -> Error {
    Error::new(ErrorKind::Forbidden, "the CRUD panel is not permitted this write")
}

impl<T, P, K> Crud<T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
{
    /// Shows the search and «New» in the table's navigation, as Advanced Widgets' grids do, and not in a toolbar above
    /// it: the search before the paging, «New» an icon among the table's actions.
    pub fn in_navigation(mut self) -> Self {
        self.panel.in_navigation = true;
        if self.panel.writes() {
            self.new_in_navigation()
        } else {
            self
        }
    }

    /// Shows the panel's own actions after the application's: «Edit» and «Delete» after the [rows'
    /// actions](Self::row_action), and «New» in the table's [navigation](Self::in_navigation) after its column chooser
    /// and its exports, as Advanced Widgets' demo shows them; before them by default.
    pub fn own_actions_last(mut self) -> Self {
        self.panel.own_last = true;
        if self.panel.in_navigation && self.panel.writes() {
            self.new_in_navigation()
        } else {
            self
        }
    }

    /// Gives the search in the table's [navigation](Self::in_navigation) the label, placeholder and button `look` has
    /// (#797).
    pub fn search_look(mut self, look: SearchLook) -> Self {
        self.panel.search_look = look;
        self
    }

    /// Draws the action `action` as `icon`, with its text as its title and its accessible name: «Edit»
    /// ([`EDIT_ACTION`]), else [`PENCIL`], «Delete» ([`DELETE_ACTION`]), else [`BIN`], a
    /// [row's action](Self::row_action) of the application's, or «New» ([`NEW_ACTION`]) in the
    /// [navigation](Self::in_navigation), else [`PLUS`].
    pub fn action_icon(mut self, action: &'static str, icon: Icon) -> Self {
        self.panel.icons.retain(|(other, _)| *other != action);
        self.panel.icons.push((action, icon));
        if action == NEW_ACTION && self.panel.in_navigation && self.panel.writes() {
            return self.new_in_navigation();
        }
        self
    }

    /// «New» among the table's actions, drawn as its icon.
    fn new_in_navigation(mut self) -> Self {
        let state = Arc::clone(&self.panel.state);
        let fill = Arc::clone(&self.panel.on_new);
        let icon = self.panel.icon_of(NEW_ACTION).unwrap_or(PLUS);
        let permits = Arc::clone(&self.panel.permits);
        let mut new = ToolbarAction::new(NEW_ACTION, "antilia-crud-new-title", icon);
        if self.panel.own_last {
            new = new.last();
        }
        self.panel.table = self
            .panel
            .table
            .toolbar_action(new, move |state_: &mut T, cx: &mut EventContext<'_>| {
                if permits(Write::Create) {
                    let crud = cx.around(TABLE);
                    open_new(&*state, &fill, state_, cx, &crud);
                }
            });
        self
    }
}

impl<T, P> Panel<T, P>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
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
        let columns = columns.and_then(find);
        let form = match form {
            Some((id, fields)) if self.writes() => Some((find(id).ok_or_else(|| parts_missing(markup))?, fields)),
            _ => None,
        };
        let edits = || self.permitted(Write::Create) || self.permitted(Write::Edit);
        if (columns.is_none() && !self.creates_only) || (form.is_none() && edits()) {
            return Err(parts_missing(markup));
        }
        Ok(Elements { columns, form })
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
        let row = (self.rows)(state).find(key);
        // What `row_actions` leaves out of the row or disables on it is refused as well, as the table does (#1833).
        if row.is_some_and(|row| !self.table.allows(row, act.action())) {
            return Err(not_permitted());
        }
        let shown = row.and_then(P::id_of);
        let Some(master) = self.master(state, cx).await? else {
            return gone(cx, crud);
        };
        let found = match shown {
            Some(key) => self
                .records
                .find_record(&key, &within(&master, cx.page_context()))
                .await?
                .map(|versioned| (key, versioned)),
            None => None,
        };
        let Some((key, Versioned { record, version })) = found else {
            return gone(cx, crud);
        };
        if !self.permitted_of(act.write(), &record) {
            return Err(not_permitted());
        }
        let name = self.name_of(&record);
        let panel = self.crud_mut(state)?;
        let opened = (act == Act::Edit && self.on_edit.is_some()).then(|| record.clone());
        match act {
            Act::Edit => {
                panel.editing = Some(Editing {
                    key: Some(key.to_string()),
                    version,
                    name,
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
        if let (Some(handler), Some(record)) = (&self.on_edit, opened) {
            handler(state, &record, cx);
        } else {
            // The dialog opened changes no rows, so they are counted once (#1822).
            cx.page_context().rows_unchanged();
        }
        Ok(())
    }

    /// The row of the panel's master, for a detail ([`detail_of`](Self::detail_of)): `Some(None)` for a panel that
    /// is none, and `None` for a detail without its master's row.
    async fn master(&self, state: &T, cx: &EventContext<'_>) -> Result<Option<Option<Master>>> {
        match &self.master {
            None => Ok(Some(None)),
            Some(check) => Ok(master_row(&**check, state, cx.page_context()).await?.map(Some)),
        }
    }

    /// Saves the record the dialog edits: see [Saving and deleting](self#saving-and-deleting). `shows` says whether
    /// the form shows a field of the record.
    async fn save(
        &self,
        state: &mut T,
        cx: &mut EventContext<'_>,
        crud: &ComponentPath,
        shows: impl Fn(&P::Row, &str) -> bool + Send,
    ) -> Result<()> {
        let Some(editing) = self.crud(state)?.editing.clone() else {
            return Ok(());
        };
        // An edited record keeps the id it was read with; a new one has none, or the key the user wrote.
        if let Some(key) = &editing.key
            && P::id_of(&editing.draft).is_none_or(|id| id.to_string() != *key)
        {
            return Err(Error::new(
                ErrorKind::BadRequest,
                "the record the CRUD panel edits has another id than the one it was read with",
            ));
        }
        let write = if editing.key.is_none() {
            Write::Create
        } else {
            Write::Edit
        };
        if !self.permitted(write) {
            return Err(not_permitted());
        }
        let version = editing.key.as_ref().map(|_| editing.version);
        let Some(master) = self.master(state, cx).await? else {
            close_edit(self.crud_mut(state)?, cx, crud);
            return gone(cx, crud);
        };
        if let Some(key) = &editing.key
            && !self
                .permits_stored(write, &parse_key::<P>(key)?, &within(&master, cx.page_context()))
                .await?
        {
            return Err(not_permitted());
        }
        let saved = self
            .records
            .save_record(&editing.draft, version, &within(&master, cx.page_context()))
            .await?;
        let key = match saved {
            Saved::Inserted(key) => key,
            Saved::Updated => parse_key::<P>(editing.key.as_deref().unwrap_or_default())?,
            Saved::Stale
                if self
                    .records
                    .find_record_of(&editing.draft, &within(&master, cx.page_context()))
                    .await?
                    .is_none() =>
            {
                close_edit(self.crud_mut(state)?, cx, crud);
                return gone(cx, crud);
            }
            Saved::Stale => return not_saved(cx, crud, Text::new(CHANGED), &[]),
            Saved::Refused(refusal) => {
                let key = match refusal.constraint {
                    Some(Constraint::Unique) => REFUSED_UNIQUE,
                    Some(Constraint::Reference) => REFUSED_REFERENCE,
                    Some(Constraint::Check) => REFUSED_CHECK,
                    Some(Constraint::Required) => REFUSED_REQUIRED,
                    None => REFUSED,
                };
                let shown = refusal.fields.iter().map(String::as_str);
                let shown: Vec<&str> = shown.filter(|id| shows(&editing.draft, id)).collect();
                let text = refusal.reason.unwrap_or_else(|| Text::new(key));
                return not_saved(cx, crud, text, &shown);
            }
            Saved::Taken => return not_saved(cx, crud, Text::new(TAKEN), &self.key_fields),
        };
        close_edit(self.crud_mut(state)?, cx, crud);
        let done = if editing.key.is_none() { ADDED } else { SAVED };
        let text = named(cx, done, self.name_of(&editing.draft).as_deref())?;
        say(cx, crud, Level::Success, text);
        if !self.creates_only {
            refresh(cx, crud, self.shows_groups_in(state));
        }
        P::announce_change(cx, key, Some((editing.draft, editing.key.is_none())));
        Ok(())
    }

    /// Whether the application permits `write` of `record`, as the records hold it: [`Crud::permits_record`].
    fn permitted_of(&self, write: Write, record: &P::Row) -> bool {
        self.permits_record
            .as_ref()
            .is_none_or(|permits| permits(write, record))
    }

    /// The same of the record whose id is `key`, read again when the application says it of each record; true for one
    /// gone, which the write itself tells of.
    async fn permits_stored(&self, write: Write, key: &P::Id, cx: &PageContext<'_>) -> Result<bool> {
        if self.permits_record.is_none() {
            return Ok(true);
        }
        let stored = self.records.find_record(key, cx).await?;
        Ok(stored.is_none_or(|stored| self.permitted_of(write, &stored.record)))
    }

    /// Deletes the record the dialog asked about: see [Saving and deleting](self#saving-and-deleting).
    async fn remove(&self, state: &mut T, cx: &mut EventContext<'_>, crud: &ComponentPath) -> Result<()> {
        let panel = self.crud_mut(state)?;
        let Some(deleting) = panel.deleting.take() else {
            panel.delete.close(cx, below(crud, &[DELETE]));
            return Ok(());
        };
        if !self.permitted(Write::Delete) {
            return Err(not_permitted());
        }
        let key = parse_key::<P>(&deleting.key)?;
        let written = match self.master(state, cx).await? {
            Some(master) => {
                let within = within(&master, cx.page_context());
                if !self.permits_stored(Write::Delete, &key, &within).await? {
                    return Err(not_permitted());
                }
                self.records.delete_record(&key, deleting.version, &within).await?
            }
            None => Written::Gone,
        };
        if let Written::Refused(refusal) = written {
            self.crud_mut(state)?.deleting = Some(deleting);
            let form = path_below(crud, &[DELETE, "confirm"]);
            let text = refusal.reason.unwrap_or_else(|| Text::new(DELETE_REFUSED));
            cx.message_for(form.clone(), Level::Error, text);
            cx.add_path(form.as_str());
            return Ok(());
        }
        self.crud_mut(state)?.delete.close(cx, below(crud, &[DELETE]));
        let (level, text) = match written {
            Written::Done => {
                let text = named(cx, DELETED, deleting.name.as_deref())?;
                P::announce_change(cx, key, None);
                (Level::Success, text)
            }
            Written::Changed => (Level::Warning, cx.text(DELETE_CHANGED)?),
            Written::Gone | Written::Refused(_) => (Level::Warning, cx.text(GONE)?),
        };
        say(cx, crud, level, text);
        refresh(cx, crud, self.shows_groups_in(state));
        Ok(())
    }

    /// The icon `action` is drawn as, if it has one.
    fn icon_of(&self, action: &str) -> Option<Icon> {
        self.icons
            .iter()
            .find(|(other, _)| *other == action)
            .map(|(_, icon)| *icon)
    }

    /// What the search does, for the panel at a path: the table keeps the records it finds, from the first page.
    fn searched(&self) -> impl Fn(&mut T, &mut EventContext<'_>, &ComponentPath) + Send + Sync + use<T, P> {
        let search = Arc::clone(&self.state);
        let heard = self.on_search.clone();
        move |state, cx, crud| {
            if let Some(crud) = search.get_mut(state) {
                let text = crud.search.trim().to_owned();
                let mut filter = crud.table.filter().clone();
                filter.search(&text);
                crud.table.set_filter(filter);
            }
            refresh(cx, crud, search.get(state).is_some_and(CrudState::shows_groups));
            if let Some(heard) = &heard {
                heard(state, cx);
            }
        }
    }

    /// The search in the table's navigation.
    fn prefix(&self) -> impl Component<T> + '_ {
        let searched = self.searched();
        let text = Within::new(&self.state, |crud| Some(&crud.search), |crud| Some(&mut crud.search));
        navigation_search(
            text,
            TEXT_FIELD_MAX_LENGTH,
            self.search_look.clone(),
            move |state: &mut T, cx: &mut EventContext<'_>, table: &ComponentPath| {
                searched(state, cx, &table.parent().unwrap_or_default());
            },
        )
    }

    /// The toolbar: the search and the button «New».
    fn toolbar(&self) -> impl Component<T> + '_ {
        let searched = self.searched();
        let new = Arc::clone(&self.state);
        let fill = Arc::clone(&self.on_new);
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
                let crud = cx.around(TOOLBAR);
                searched(state, cx, &crud);
            }),
            new: look::dressed(
                Link::new(move |state: &mut T, cx: &mut EventContext<'_>| {
                    let crud = cx.around(TOOLBAR);
                    open_new(&*new, &fill, state, cx, &crud);
                }),
                &[Part::BUTTON, Part::BUTTON_PRIMARY],
            )
            .visible_when({
                let writes = self.writes();
                let permits = Arc::clone(&self.permits);
                move |_: &T| writes && permits(Write::Create)
            }),
        })
    }

    /// The dialog or floating panel that creates or edits a record, its fields those of the panel's element `form`,
    /// and its element in the panel's template.
    fn edit_dialog<'a>(
        &'a self,
        (form, fields): (&'a Markup, &'a dyn Component<P::Row>),
    ) -> (Box<dyn Component<T> + 'a>, &'static Markup) {
        let state = Arc::clone(&self.state);
        let open = Within::new(&self.state, |crud| Some(&crud.edit), |crud| Some(&mut crud.edit));
        let close = move |state_: &mut T, _cx: &mut EventContext<'_>| {
            if let Some(crud) = state.get_mut(state_) {
                crud.editing = None;
            }
        };
        let form = EditForm::new(self, form, fields);
        match &self.floating {
            Some(placement) => {
                let placement = Arc::clone(placement);
                let record = Arc::clone(&self.state);
                let describe = self.describe.clone();
                let panel = FloatingPanel::new(open, |_: &T| String::new())
                    .title_key(move |state_: &T| edit_title(record.get(state_), describe.as_deref()))
                    .placement(move |state_: &T| placement(state_))
                    .on_close(close)
                    .with_children(Only(EDIT_FORM, form));
                (Box::new(panel), part_markup(EDIT_FLOATING))
            }
            None => {
                let dialog = Dialog::new(open).on_close(close);
                let dialog = match self.size {
                    Some(size) => dialog.size(size),
                    None => dialog,
                };
                let dialog = if self.confirm_discard {
                    dialog.confirm_discard()
                } else {
                    dialog
                };
                let dialog = dialog.with_children(crud_view::Edit {
                    title: Title(self),
                    form,
                });
                (Box::new(dialog), part_markup(EDIT))
            }
        }
    }

    /// The dialog or floating panel that asks whether to delete a record, and its element.
    fn delete_dialog(&self) -> (Box<dyn Component<T> + '_>, &'static Markup) {
        let state = Arc::clone(&self.state);
        let open = Within::new(&self.state, |crud| Some(&crud.delete), |crud| Some(&mut crud.delete));
        let close = move |state_: &mut T, _cx: &mut EventContext<'_>| {
            if let Some(crud) = state.get_mut(state_) {
                crud.deleting = None;
            }
        };
        let confirm = ConfirmForm::new(self);
        match &self.floating {
            Some(placement) => {
                let placement = Arc::clone(placement);
                let panel = FloatingPanel::new(open, |_: &T| String::new())
                    .title_key(|_: &T| ("antilia-crud-delete-title", Args::new()))
                    .placement(move |state_: &T| placement(state_))
                    .on_close(close)
                    .with_children(Only("confirm", confirm));
                (Box::new(panel), part_markup(DELETE_FLOATING))
            }
            None => {
                let dialog = Dialog::new(open)
                    .on_close(close)
                    .with_children(crud_view::Delete { confirm });
                (Box::new(dialog), part_markup(DELETE))
            }
        }
    }

    /// Whether the panel shows its chart, rather than its table.
    fn shows_chart(&self, state: &T) -> bool {
        self.chart.as_ref().is_some_and(|chart| chart.charts)
            && self.state.get(state).is_some_and(CrudState::shows_chart)
    }

    /// Whether the panel shows its groups of rows (#883), rather than its table or its chart.
    fn shows_groups_in(&self, state: &T) -> bool {
        self.showing_groups(state).is_some()
    }

    /// The chart's parts, while the panel shows its groups of rows (#883) rather than its table.
    fn showing_groups(&self, state: &T) -> Option<&charts::ChartParts<T>> {
        self.chart
            .as_ref()
            .filter(|chart| chart.rows && self.state.get(state).is_some_and(CrudState::shows_groups))
    }

    /// Renders the panel's list in its element `markup`: its toolbar, views, filters, facets, messages and table, or
    /// its chart or groups.
    fn render_list(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        let parts = self.elements(markup)?;
        let Some(columns) = parts.columns else {
            return Err(parts_missing(markup));
        };
        let shown = (self.rows)(state);
        let charts = self.shows_chart(state);
        if !charts && shown.per_page() != self.per_page && !self.table.offers(shown.per_page()) {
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
        if !self.in_navigation {
            cx.render_child(TOOLBAR, &self.toolbar(), part_markup(TOOLBAR), state)?;
        }
        if let Some(viewing) = &self.viewing {
            cx.render_child(views::SAVED, &*viewing(), views::markup(), state)?;
        }
        if let Some(filtering) = self.filters_above() {
            cx.render_child(
                filters::FILTERS,
                &*filtering.part(&self.state),
                filters::markup(),
                state,
            )?;
        }
        if let Some(chart) = &self.chart {
            let (views, views_markup) = chart.views(&self.state);
            cx.render_child(charts::VIEWS, &views, views_markup, state)?;
        }
        let faceted = self.faceted();
        if let Some((facets, chips)) = &faceted {
            cx.out().markup("<div class=\"antilia-crud-faceted\">");
            cx.render_child(facets::FACETS, &**facets, facets::markup(), state)?;
            cx.out().markup("<div class=\"antilia-crud-faceted-rows\">");
            cx.render_child(facets::CHIPS, &**chips, facets::chips_markup(), state)?;
        }
        cx.render_child(MESSAGES, &FeedbackPanel::of(""), part_markup(MESSAGES), state)?;
        match (self.chart.as_ref().filter(|_| charts), self.showing_groups(state)) {
            (Some(chart), _) => {
                let (charted, charted_markup) = chart.chart(&self.state);
                cx.render_child(TABLE, &charted, charted_markup, state)?;
            }
            (None, Some(chart)) => {
                for id in [grouped::GROUPS, TABLE, grouped::REST] {
                    if id == TABLE {
                        if grouped::opens(state, &*self.state, &*chart.groups) {
                            cx.render_child(TABLE, &Listed(self), columns, state)?;
                        }
                    } else if let Some((part, markup)) = grouped::part(id, &self.state, &chart.charting, &chart.groups)
                    {
                        cx.render_child(id, &*part, markup, state)?;
                    }
                }
            }
            (None, None) => cx.render_child(TABLE, &Listed(self), columns, state)?,
        }
        if faceted.is_some() {
            cx.out().markup("</div></div>");
        }
        Ok(())
    }

    /// The form and the chips of the facets, the filters among them (#896).
    fn faceted(&self) -> Option<Parts<T>> {
        self.faceting
            .as_ref()
            .and_then(|faceting| faceting.parts(self.filtering.as_ref(), &self.master))
    }

    /// The filters, when they show above the table: a panel with facets shows them among the facets (#896).
    fn filters_above(&self) -> Option<&filters::Filtering<P::Filter>> {
        let faceted = self.faceting.as_ref().is_some_and(|faceting| !faceting.is_empty());
        self.filtering
            .as_ref()
            .filter(|filtering| !filtering.is_empty() && !faceted)
    }

    /// The panel's part `id`, its element in `markup`, the panel's.
    fn part<'a>(&'a self, markup: &'a Markup, state: &T, id: &str) -> Result<Option<Child<'a, T>>> {
        if self.picks.is_some() {
            return Ok((id == picks::PICK).then(|| {
                let (pick, pick_markup) = self.pick_dialog(markup);
                Child::owned(pick, pick_markup)
            }));
        }
        let parts = self.elements(markup)?;
        if self.creates_only && id != MESSAGES && id != EDIT {
            return Ok(None);
        }
        Ok(match id {
            EDIT => parts.form.map(|form| {
                let (edit, markup) = self.edit_dialog(form);
                Child::owned(edit, markup)
            }),
            DELETE if self.writes() => {
                let (delete, markup) = self.delete_dialog();
                Some(Child::owned(delete, markup))
            }
            _ => self.list_part(markup, state, id)?,
        })
    }

    /// The part `id` of the panel's list, its element in `markup`, the panel's.
    fn list_part<'a>(&'a self, markup: &'a Markup, state: &T, id: &str) -> Result<Option<Child<'a, T>>> {
        let parts = self.elements(markup)?;
        Ok(match id {
            TOOLBAR => Some(Child::owned(Box::new(self.toolbar()), part_markup(TOOLBAR))),
            filters::FILTERS => self
                .filters_above()
                .map(|filtering| Child::owned(filtering.part(&self.state), filters::markup())),
            views::SAVED => self
                .viewing
                .as_ref()
                .map(|viewing| Child::owned(viewing(), views::markup())),
            facets::FACETS => self.faceted().map(|(facets, _)| Child::owned(facets, facets::markup())),
            facets::CHIPS => self
                .faceted()
                .map(|(_, chips)| Child::owned(chips, facets::chips_markup())),
            charts::VIEWS => self.chart.as_ref().map(|chart| {
                let (views, markup) = chart.views(&self.state);
                Child::owned(Box::new(views), markup)
            }),
            MESSAGES => Some(Child::owned(Box::new(FeedbackPanel::of("")), part_markup(MESSAGES))),
            grouped::GROUPS | grouped::REST => self.showing_groups(state).and_then(|chart| {
                let (part, markup) = grouped::part(id, &self.state, &chart.charting, &chart.groups)?;
                Some(Child::owned(part, markup))
            }),
            TABLE => match self.chart.as_ref().filter(|_| self.shows_chart(state)) {
                Some(chart) if parts.columns.is_some() => {
                    let (charted, markup) = chart.chart(&self.state);
                    Some(Child::owned(Box::new(charted), markup))
                }
                _ => parts
                    .columns
                    .map(|columns| Child::owned(Box::new(Listed(self)), columns)),
            },
            _ => None,
        })
    }

    /// Visits the parts of the panel's list, its element `markup`, the panel's.
    fn each_list_part(
        &self,
        markup: &Markup,
        state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        for id in LIST_PARTS {
            if let Some(child) = self.list_part(markup, state, id)? {
                visit(id, child)?;
            }
        }
        Ok(())
    }

    /// Whether the panel creates, edits and deletes its records: not when they only list, nor when it picks.
    fn writes(&self) -> bool {
        P::WRITES && self.picks.is_none()
    }

    /// Whether the panel writes and the application [permits](Self::permits) `write`, for the request being answered.
    fn permitted(&self, write: Write) -> bool {
        self.writes() && (self.permits)(write)
    }
}

impl<T, P> Component<T> for Panel<T, P>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        if cx.markup_id(markup).is_none() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("a Crud needs an element of its own, at {}", markup.location()),
            ));
        }
        let parts = self.elements(markup)?;
        self.look.mark(state, cx);
        if self.creates_only {
            cx.append_attribute("class", CLASS, " ");
            cx.open_tag(markup);
            cx.render_child(MESSAGES, &FeedbackPanel::of(""), part_markup(MESSAGES), state)?;
            let (edit, edit_markup) = self.edit_dialog(parts.form.ok_or_else(|| parts_missing(markup))?);
            cx.render_child(EDIT, &*edit, edit_markup, state)?;
            cx.close_tag(markup);
            return Ok(());
        }
        if self.picks.is_some() {
            cx.append_attribute("class", CLASS, " ");
            cx.open_tag(markup);
            let (pick, pick_markup) = self.pick_dialog(markup);
            cx.render_child(picks::PICK, &*pick, pick_markup, state)?;
            cx.close_tag(markup);
            return Ok(());
        }
        cx.append_attribute("class", CLASS, " ");
        if self.floating.is_some() {
            cx.append_attribute("class", FLOATING_CLASS, " ");
        }
        cx.open_tag(markup);
        self.render_list(markup, state, cx)?;
        if let Some(form) = parts.form {
            let (edit, edit_markup) = self.edit_dialog(form);
            cx.render_child(EDIT, &*edit, edit_markup, state)?;
        }
        if self.writes() {
            let (delete, delete_markup) = self.delete_dialog();
            cx.render_child(DELETE, &*delete, delete_markup, state)?;
        }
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

    /// A panel that only creates opens its dialog on a new record when a [`Create`] of its records' type is announced.
    fn on_announcement(&self, announcement: &mut Announcement<'_, T>) {
        self.hear_pick(announcement);
        if let Some(faceting) = &self.faceting {
            (faceting.picked)(&faceting.faceting, announcement);
        }
        if self.creates_only {
            announcement.hear(|_: &Create<P::Row>, state: &mut T, cx: &mut EventContext<'_>| {
                let crud = cx.path().clone();
                open_new(&*self.state, &self.on_new, state, cx, &crud);
                Ok(())
            });
        }
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        if self.picks.is_some() {
            if let Some(child) = self.part(markup, state, picks::PICK)? {
                visit(picks::PICK, child)?;
            }
            return Ok(());
        }
        for id in LIST_PARTS.into_iter().chain([EDIT, DELETE]) {
            if let Some(child) = self.part(markup, state, id)? {
                visit(id, child)?;
            }
        }
        Ok(())
    }

    /// Gives its parts, its table and its dialogs its own look, if it has one (#301).
    fn provide(&self, state: &T, given: &mut bails::Given<'_>) {
        self.look.provide(state, given);
    }

    fn head(&self, state: &T, head: &mut Head<'_>) -> Result<()> {
        self.look.head(state, head);
        head.style(assets::THEMES_CSS.url());
        head.style(assets::LOOK_CSS.url());
        head.style(assets::DATA_TABLE_CSS.url());
        // The buttons' styles, `.ant-button`, which Advanced Widgets ships in the wizard's style sheet and the
        // uploader's alone; the wizard's other rules are its own classes'. Until a style sheet of the buttons' own
        // ships: reiern70/advanced-widgets#206.
        head.style(assets::WIZARD_CSS.url());
        head.style(CRUD_CSS.url());
        if self.chart.as_ref().is_some_and(|chart| chart.charts) {
            head.style(crate::chart::CHART_CSS.url());
        }
        Ok(())
    }
}

impl<T, P, K> Component<T> for Crud<T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        self.panel.render(markup, state, cx)
    }

    fn has_markup_id(&self) -> bool {
        self.panel.has_markup_id()
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &T, id: &str) -> Option<Child<'a, T>> {
        self.panel.child(markup, state, id)
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, T>) {
        self.panel.on_announcement(announcement);
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        self.panel.for_each_child(markup, state, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.panel.child_ids(markup)
    }

    fn provide(&self, state: &T, given: &mut bails::Given<'_>) {
        self.panel.provide(state, given);
    }

    fn head(&self, state: &T, head: &mut Head<'_>) -> Result<()> {
        self.panel.head(state, head)
    }
}

/// The one child of a floating panel's element.
struct Only<C>(&'static str, C);

impl<S, C: Component<S>> Children<S> for Only<C> {
    fn get(&self, id: &str) -> Option<&dyn Component<S>> {
        if id == self.0 { Some(&self.1) } else { None }
    }
}

/// The path below `crud` at `ids`, as text.
fn below(crud: &ComponentPath, ids: &[&str]) -> String {
    path_below(crud, ids).as_str().to_owned()
}

/// What the event sent to `target` needs of the rows of the panel at `crud` (#1678).
fn needs(crud: &str, target: &ComponentPath, cx: &PageContext<'_>) -> Needs {
    let Some(inside) = target
        .as_str()
        .strip_prefix(crud)
        .and_then(|inside| inside.strip_prefix(':'))
    else {
        return Needs::Rows;
    };
    let mut segments = inside.split(':');
    match (segments.next(), segments.next()) {
        (Some("toolbar"), Some("search")) | (Some(filters::FILTERS), Some("form")) | (Some(TABLE), Some(SEARCH)) => {
            Needs::Nothing
        }
        // The tabs, and the forms that choose what the chart and the groups group by, read neither rows nor groups
        // (#1806).
        (Some(charts::VIEWS), _) | (Some(charts::CHARTED | grouped::GROUPS), Some("form")) => Needs::Nothing,
        (Some(TABLE), _) => Needs::of(&format!("{crud}:{TABLE}"), target, cx.event()),
        _ => Needs::Rows,
    }
}

/// The path below `crud` at `ids`.
fn path_below(crud: &ComponentPath, ids: &[&str]) -> ComponentPath {
    let mut path = crud.clone();
    for id in ids {
        path.push(id).expect("the ids of the panel's parts are path segments");
    }
    path
}

/// Whether the component being rendered, or one in it, has an error message.
fn has_errors(cx: &RenderContext<'_>) -> bool {
    let depth = cx.path().depth();
    cx.feedback().messages().iter().any(|message| {
        let mut at = message.path().clone();
        while at.depth() > depth {
            at = at.parent().unwrap_or_default();
        }
        message.level() == Level::Error && at == *cx.path()
    })
}

/// The key the panel's state keeps, as the records take it.
fn parse_key<P>(key: &str) -> Result<P::Id>
where
    P: Records,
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

/// Renders the table again by Ajax, after its rows changed; without it, the browser loads the whole page.
///
/// While it shows its groups (#883), the `whole` panel: their counts and the table under the one opened.
fn refresh(cx: &mut EventContext<'_>, crud: &ComponentPath, whole: bool) {
    if whole {
        if cx.is_ajax() {
            cx.add_path(crud.as_str());
        }
    } else if cx.is_ajax() {
        table::reload(cx, &below(crud, &[TABLE]));
    }
}

/// Opens the dialog of the panel at `crud` on a new record.
fn open_new<T, R: Keyed + Default, F>(
    lens: &dyn Lens<T, Target = CrudState<R, F>>,
    fill: &NewOf<T, R>,
    state: &mut T,
    cx: &mut EventContext<'_>,
    crud: &ComponentPath,
) {
    let mut draft = R::default();
    if let Some(fill) = fill.get() {
        fill(state, &mut draft);
    }
    if let Some(panel) = lens.get_mut(state) {
        panel.editing = Some(Editing {
            key: None,
            version: 0,
            name: None,
            draft,
        });
        panel.edit.open(cx, below(crud, &[EDIT]));
    }
}

/// The answer to a key that is not one of the rows shown, or of a record gone since: a warning, and the rows again.
fn gone(cx: &mut EventContext<'_>, crud: &ComponentPath) -> Result<()> {
    let text = cx.text(GONE)?;
    say(cx, crud, Level::Warning, text);
    refresh(cx, crud, false);
    Ok(())
}

/// The key and the arguments of the title over the form: «New», or «Edit» with the record's name if the panel names
/// records.
fn edit_title<R, F>(panel: Option<&CrudState<R, F>>, describe: Option<&Describe<R>>) -> (&'static str, Args) {
    let Some(editing) = panel.and_then(|panel| panel.editing.as_ref()) else {
        return (EDIT_TITLE, Args::new());
    };
    if editing.key.is_none() {
        return ("antilia-crud-new-title", Args::new());
    }
    let name = editing
        .name
        .clone()
        .or_else(|| describe.map(|describe| describe(&editing.draft)));
    match name {
        Some(name) => (EDIT_TITLE_RECORD, Args::new().with("record", name)),
        None => (EDIT_TITLE, Args::new()),
    }
}

/// Closes the dialog that edits, forgetting the record.
fn close_edit<R, F>(panel: &mut CrudState<R, F>, cx: &mut EventContext<'_>, crud: &ComponentPath) {
    panel.editing = None;
    panel.edit.close(cx, below(crud, &[EDIT]));
}

/// The rows added to the panel's table when it is infinite (#1010), with the column of the rows' actions.
struct ListedRows<'a, T, P: Records> {
    listed: Listed<'a, T, P>,
    table: &'a Markup,
    /// The table's own, which holds the components of its cells.
    rows: Box<dyn Component<T> + 'a>,
}

impl<T, P> Component<T> for ListedRows<'_, T, P>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        self.listed.with_extras(cx, |extras, cx| {
            self.listed
                .0
                .table
                .render_added(self.table, markup, state, Some(extras), cx)
        })
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'b>(&'b self, markup: &'b Markup, state: &T, id: &str) -> Option<Child<'b, T>> {
        self.rows.child(markup, state, id)
    }

    fn find_children<'b>(&'b self, markup: &'b Markup, state: &T, ids: &[&str]) -> Vec<Option<Child<'b, T>>> {
        self.rows.find_children(markup, state, ids)
    }
}

/// The data table of Advanced Widgets in the panel, with the column of the rows' actions; the panel answers those.
struct Listed<'a, T, P: Records>(&'a Panel<T, P>);

impl<T, P> Listed<'_, T, P>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
{
    /// Gives `render` what the panel adds to its table.
    fn with_extras(
        &self,
        cx: &mut RenderContext<'_>,
        render: impl FnOnce(&Extras<'_, T>, &mut RenderContext<'_>) -> Result<()>,
    ) -> Result<()> {
        let mut buttons = HtmlWriter::new();
        let mut actions = Vec::with_capacity(self.0.row_actions.len() + 2);
        if self.0.own_last {
            actions.extend_from_slice(&self.0.row_actions);
        }
        for (action, write) in [(EDIT_ACTION, Write::Edit), (DELETE_ACTION, Write::Delete)] {
            if self.0.permitted(write) {
                actions.push(action);
            }
        }
        if !self.0.own_last {
            actions.extend_from_slice(&self.0.row_actions);
        }
        for &action in &actions {
            // Links, which work without JavaScript too (#131), drawn as buttons.
            buttons.markup("<a role=\"button\"");
            buttons.attribute("class", &format!("{ROW_BUTTON} {action}"));
            buttons.attribute("data-dt-action", action);
            let text = cx.text(action)?;
            buttons.attribute("title", &text);
            buttons.attribute("aria-label", &text);
            buttons.markup(">");
            self.0.icon_of(action).unwrap_or(PLUS).write(&mut buttons);
            buttons.markup("</a>");
        }
        let search = self.0.prefix();
        let extras = Extras {
            class: TABLE_CLASS,
            column: if actions.is_empty() {
                None
            } else {
                Some((ACTIONS, cx.text(ACTIONS)?, buttons.into_string()))
            },
            after: self.0.actions_after,
            prefix: self.0.in_navigation.then(|| table::Prefix {
                id: SEARCH,
                component: &search,
                markup: part_markup(PREFIX),
                after_actions: self.0.search_look.is_after_actions(),
            }),
        };
        render(&extras, cx)
    }
}

impl<T, P> Component<T> for Listed<'_, T, P>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        self.with_extras(cx, |extras, cx| {
            self.0.table.render_with(markup, state, Some(extras), cx)
        })
    }

    fn is_loadless(&self) -> bool {
        self.0.table.is_loadless()
    }

    fn is_handleless(&self) -> bool {
        self.0.table.is_handleless()
    }

    /// The table writes its element, with the id of its path.
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'b>(&'b self, markup: &'b Markup, state: &T, id: &str) -> Option<Child<'b, T>> {
        if self.0.in_navigation && id == SEARCH {
            return Some(Child::owned(Box::new(self.0.prefix()), part_markup(PREFIX)));
        }
        let child = self.0.table.child(markup, state, id)?;
        if id == table::ROWS_SEGMENT {
            let rows = ListedRows {
                listed: Listed(self.0),
                table: markup,
                rows: self.0.table.rows_child(markup),
            };
            return Some(Child::owned(Box::new(rows), table::cell_markup()));
        }
        Some(child)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        if self.0.in_navigation {
            visit(SEARCH, Child::owned(Box::new(self.0.prefix()), part_markup(PREFIX)))?;
        }
        self.0.table.for_each_child(markup, state, visit)
    }

    /// A row's action edit or delete, sent by the client or by the action's link, is the panel's; the others, as
    /// paging and sorting, the table's.
    fn on_event<'b>(
        &'b self,
        event: &'b Event,
        state: &'b mut T,
        cx: &'b mut EventContext<'_>,
    ) -> BoxFuture<'b, Result<()>> {
        let requested = match table::requested(event) {
            Ok(requested) => requested,
            Err(error) => return Box::pin(ready(Err(error))),
        };
        let act = requested.as_ref().and_then(|(action, key)| {
            let act = match action.as_str() {
                EDIT_ACTION => Act::Edit,
                DELETE_ACTION => Act::Delete,
                _ => return None,
            };
            Some((act, key.clone().unwrap_or_default()))
        });
        match act {
            Some(_) if !self.0.writes() => Box::pin(ready(Err(Error::new(
                ErrorKind::BadRequest,
                "the CRUD panel only lists these records",
            )))),
            Some((act, _)) if !self.0.permitted(act.write()) => Box::pin(ready(Err(not_permitted()))),
            Some((act, key)) => Box::pin(async move {
                cx.keep_page();
                let crud = cx.around(TABLE);
                self.0.act(act, &key, state, cx, &crud).await
            }),
            None => self.0.table.on_event(event, state, cx),
        }
    }

    /// The table's exports (#412) and JSON rows, a detail's read within its master's row (#933).
    fn on_resource<'b>(
        &'b self,
        name: &'b str,
        params: &'b Params,
        state: &'b mut T,
        cx: &'b ResourceContext<'_>,
    ) -> BoxFuture<'b, Result<Answer>> {
        let Some(check) = &self.0.master else {
            return self.0.table.on_resource(name, params, state, cx);
        };
        Box::pin(async move {
            let master = master_row(&**check, state, cx.page_context()).await?;
            let page = master.as_ref().map(|master| master.context(&cx.page_context()));
            self.0.table.resource_within(name, params, state, cx, page).await
        })
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, T>) {
        self.0.table.on_announcement(announcement);
    }

    fn head(&self, state: &T, head: &mut Head<'_>) -> Result<()> {
        self.0.table.head(state, head)
    }
}

/// The title of the dialog that edits: a new record, or one edited.
struct Title<'a, T, P: Records>(&'a Panel<T, P>);

impl<T, P> Component<T> for Title<'_, T, P>
where
    T: Send + Sync,
    P: Records,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        let (key, args) = edit_title(self.0.state.get(state), self.0.describe.as_deref());
        let text = cx.text_with(key, &args)?;
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

/// The form of the dialog that edits, made anew for each render and each event: its messages, the application's
/// fields, «Save» and «Cancel».
struct EditForm<'a, T, P: Records> {
    crud: &'a Panel<T, P>,
    form: Box<dyn Component<T> + 'a>,
    /// The application's fields, and the element they are written with.
    fields: &'a dyn Component<P::Row>,
    markup: &'a Markup,
    /// Whether the form took the input of the submit being answered: not one of a button that keeps the input, or that
    /// skips its checks, which runs its own handler alone (#1836).
    taken: AtomicBool,
}

impl<'a, T, P> EditForm<'a, T, P>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
{
    fn new(crud: &'a Panel<T, P>, markup: &'a Markup, fields: &'a dyn Component<P::Row>) -> Self {
        let state = Arc::clone(&crud.state);
        let form = Form::new(crud_view::edit::Form {
            messages: FeedbackPanel::within_parent(),
            fields: OnDraft {
                draft: &crud.draft,
                child: Child::borrowed(fields, markup),
                fixed: false,
                key_fields: Some(&crud.key_fields),
            },
            save: look::dressed(
                Button::new(|_: &mut T, _: &mut EventContext<'_>| {}),
                &[Part::BUTTON, Part::BUTTON_PRIMARY],
            ),
            cancel: look::dressed(
                Link::new(move |state_: &mut T, cx: &mut EventContext<'_>| {
                    // `<panel>:edit:form:cancel`
                    let crud = cx.around(EDIT);
                    if let Some(panel) = state.get_mut(state_) {
                        close_edit(panel, cx, &crud);
                    }
                }),
                &[Part::BUTTON],
            ),
        })
        // Enter in a field saves, though the fields may hold a button, which comes before «Save».
        .default_button("save");
        // The form writes the attributes of the check; the handler runs in `validated`.
        let form = if crud.validating.is_some() {
            form.validating(|_, _| {})
        } else {
            form
        };
        Self {
            crud,
            form: Box::new(form),
            fields,
            markup,
            taken: AtomicBool::new(false),
        }
    }
}

/// The form's elements are those of the panel's template; the struct names them for the template's check.
impl<T, P: Records> WithChildren for EditForm<'_, T, P> {
    type Children = crud_view::edit::Form<(), (), (), ()>;
}

impl<T, P> Component<T> for EditForm<'_, T, P>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        // The fields of a form refused are written with what was typed, so the browser sees no change in them (#1187).
        if has_errors(cx) {
            cx.set_attribute("data-modified", "true");
        }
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

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.form.child_ids(markup)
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
        if !self.taken.swap(false, Ordering::Relaxed) {
            return Box::pin(ready(Ok(())));
        }
        Box::pin(async move {
            let crud = cx.around(EDIT);
            let shows = |record: &P::Row, id: &str| {
                let field = self.fields.child(self.markup, record, id);
                field.is_some_and(|field| field.component().is_visible(record))
            };
            self.crud.save(state, cx, &crud, shows).await
        })
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, T>) {
        self.form.on_announcement(announcement);
    }

    fn provide(&self, state: &T, given: &mut bails::Given<'_>) {
        self.form.provide(state, given);
        // The fields are of the record: the rules of a form around are of another state.
        FormRules::hide(given);
        if let Some(record) = self.crud.draft.get(state) {
            FormRules::give(&self.crud.validators, record, given);
        }
    }

    fn form_part(&self) -> Option<FormPart<'_, T>> {
        Some(FormPart::Form(self))
    }
}

impl<T, P> FormHandler<T> for EditForm<'_, T, P>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
{
    /// The panel's validators, their paths from the form's element.
    fn validate(&self, state: &T, cx: &PageContext<'_>) -> Vec<ValidationError> {
        let Some(record) = self.crud.draft.get(state) else {
            return Vec::new();
        };
        self.crud
            .validators
            .iter()
            .filter_map(|validator| validate_within(validator.as_ref(), record, cx, FIELDS).err())
            .collect()
    }

    fn checks_dependents(&self) -> bool {
        true
    }

    /// The record is saved as the form answers its event, once every handler ran.
    fn submit<'a>(&'a self, _state: &'a mut T, _cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        self.taken.store(true, Ordering::Relaxed);
        Box::pin(std::future::ready(()))
    }

    /// Shows the input refused in the dialog, which stays open.
    fn refuse<'a>(&'a self, _state: &'a mut T, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        cx.add_self();
        Box::pin(std::future::ready(()))
    }

    /// A form around the panel leaves the dialog's form alone (#163): only «Save» submits it.
    fn independent(&self) -> bool {
        true
    }

    fn validates_as_typed(&self) -> bool {
        self.crud.validating.is_some()
    }

    fn validated<'a>(&'a self, state: &'a mut T, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        if let Some(handler) = &self.crud.validating {
            handler(state, cx);
        }
        Box::pin(std::future::ready(()))
    }
}

/// A component of the record, in the tree of the page: it reads and writes the record the dialog edits.
struct OnDraft<'a, T, R, F> {
    draft: &'a Within<T, R, F, R>,
    child: Child<'a, R>,
    /// A field of the key of a record edited: disabled, so its input is never taken.
    fixed: bool,
    /// The fields of the key, on the application's fields as a whole: they are written with their element of the page's
    /// template, not with the one of the form's.
    key_fields: Option<&'a [&'static str]>,
}

impl<'a, T: Send + Sync, R: Send + Sync + 'static, F: 'static> OnDraft<'a, T, R, F> {
    fn inner(&self) -> &dyn Component<R> {
        self.child.component()
    }

    /// The element `inner` is written with, where the tree gives `markup`.
    fn own_markup<'b>(&self, markup: &'b Markup) -> &'b Markup
    where
        'a: 'b,
    {
        match self.key_fields {
            Some(_) => self.child.markup(),
            None => markup,
        }
    }

    /// `child`, the one of `inner` at `id`: a field of the key is fixed if the record was read.
    fn below<'b>(&self, state: &T, id: &str, child: Child<'b, R>) -> Child<'b, T>
    where
        'a: 'b,
        T: 'b,
    {
        let markup = child.markup();
        let fixed = self.key_fields.is_some_and(|ids| ids.contains(&id))
            && self.draft.state.get(state).is_some_and(|panel| !panel.is_new());
        Child::owned(
            Box::new(OnDraft {
                draft: self.draft,
                child,
                fixed,
                key_fields: None,
            }),
            markup,
        )
    }
}

/// Keeps the dialog that edits open with `text`, on the form's `fields`, or above the form without any.
fn not_saved(cx: &mut EventContext<'_>, crud: &ComponentPath, text: Text, fields: &[&str]) -> Result<()> {
    let form = path_below(crud, &[EDIT, EDIT_FORM]);
    if fields.is_empty() {
        cx.message_for(form.clone(), Level::Error, text.clone());
    }
    for id in fields {
        cx.message_for(path_below(&form, &[FIELDS, id]), Level::Error, text.clone());
    }
    cx.add_path(form.as_str());
    Ok(())
}

/// No record is edited: the dialog closed since the page was rendered.
fn no_draft() -> Error {
    Error::new(ErrorKind::NotFound, "the CRUD panel edits no record")
}

impl<T: Send + Sync, R: Send + Sync + 'static, F: 'static> Component<T> for OnDraft<'_, T, R, F> {
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        let Some(record) = self.draft.get(state) else {
            return Ok(());
        };
        // `inner` renders its fields as the record's, which are not fixed: the request keeps the answers of these.
        for id in self.key_fields.unwrap_or_default() {
            if let Some(field) = self.child(markup, state, id)
                && let Ok(path) = cx.path().child(id)
            {
                configure::of(field.component(), path.as_str(), state);
            }
        }
        self.inner().render(self.own_markup(markup), record, cx)
    }

    fn is_visible(&self, state: &T) -> bool {
        self.draft
            .get(state)
            .is_some_and(|record| self.inner().is_visible(record))
    }

    fn is_enabled(&self, state: &T) -> bool {
        !self.fixed
            && self
                .draft
                .get(state)
                .is_some_and(|record| self.inner().is_enabled(record))
    }

    fn is_required(&self, state: &T) -> bool {
        self.draft
            .get(state)
            .is_some_and(|record| self.inner().is_required(record))
    }

    fn field_label(&self, state: &T) -> Option<bails::form::MessageText> {
        self.draft
            .get(state)
            .and_then(|record| self.inner().field_label(record))
    }

    fn form_submitter(&self, event: &str) -> Option<FormSubmitter<'_, T>> {
        let submitter = self.inner().form_submitter(event)?;
        Some(FormSubmitter::new(SubmitterOnDraft(submitter, self.draft)))
    }

    fn configure(&self, state: &T, configure: &mut Configure) {
        if let Some(record) = self.draft.get(state) {
            self.inner().configure(record, configure);
        }
        if self.fixed {
            configure.set_enabled(false);
        }
    }

    fn loaders(&self, state: &T, loads: &mut Loads<'_>) {
        if let Some(record) = self.draft.get(state) {
            self.inner().loaders(record, loads);
        }
    }

    fn hears_presence(&self) -> bool {
        self.inner().hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn RowPresence<T>> {
        self.inner().row_presence().map(|_| self as &dyn RowPresence<T>)
    }

    fn is_deaf(&self) -> bool {
        self.inner().is_deaf()
    }

    fn is_loadless(&self) -> bool {
        self.inner().is_loadless()
    }

    fn is_handleless(&self) -> bool {
        self.inner().is_handleless()
    }

    fn presence(&self, state: &T, presence: Presence, cx: &mut HookContext<'_>) {
        if let Some(record) = self.draft.get(state) {
            self.inner().presence(record, presence, cx);
        }
    }

    fn rendering(&self, state: &T, stage: Stage, cx: &mut RenderContext<'_>) {
        if let Some(record) = self.draft.get(state) {
            self.inner().rendering(record, stage, cx);
        }
    }

    fn placeholder(&self) -> bool {
        self.inner().placeholder()
    }

    fn is_lazy(&self) -> bool {
        self.inner().is_lazy()
    }

    fn has_markup_id(&self) -> bool {
        self.inner().has_markup_id()
    }

    fn carries(&self, handle: bails::Handle) -> bool {
        self.inner().carries(handle)
    }

    fn timers(&self) -> usize {
        self.inner().timers()
    }

    fn control_id(&self, id: String) -> String {
        self.inner().control_id(id)
    }

    fn child<'b>(&'b self, markup: &'b Markup, state: &T, id: &str) -> Option<Child<'b, T>> {
        let record = self.draft.get(state)?;
        let child = self.inner().child(self.own_markup(markup), record, id)?;
        Some(self.below(state, id, child))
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
        self.inner()
            .for_each_child(self.own_markup(markup), record, &mut |id, child| {
                visit(id, self.below(state, id, child))
            })
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.inner().child_ids(self.own_markup(markup))
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        let Some(record) = self.draft.get(state) else {
            return Ok(());
        };
        self.inner()
            .for_each_closed_child(self.own_markup(markup), record, &mut |id, child| {
                visit(id, self.below(state, id, child))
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

    fn feedback_panel(&self) -> Option<&FeedbackPanel> {
        self.inner().feedback_panel()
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

/// The rows a component of the record renders itself, whose hooks see the record.
impl<T: Send + Sync, R: Send + Sync + 'static, F: 'static> RowPresence<T> for OnDraft<'_, T, R, F> {
    fn each_row(&self, state: &T, row: &mut EachRow<'_>) -> Result<()> {
        match (self.inner().row_presence(), self.draft.get(state)) {
            (Some(rows), Some(record)) => rows.each_row(record, row),
            _ => Ok(()),
        }
    }

    fn presence(&self, state: &T, row: &KeptRow, presence: Presence, cx: &mut HookContext<'_>) {
        if let (Some(rows), Some(record)) = (self.inner().row_presence(), self.draft.get(state)) {
            rows.presence(record, row, presence, cx);
        }
    }
}

/// A form inside the record's fields: its checks and handlers see the record, and the forms around it see what it is,
/// one that is independent or that checks its input as the user types (#384).
impl<T: Send + Sync, R: Send + Sync + 'static, F: 'static> FormHandler<T> for OnDraft<'_, T, R, F> {
    fn validate(&self, state: &T, cx: &PageContext<'_>) -> Vec<ValidationError> {
        match (self.inner().form_part(), self.draft.get(state)) {
            (Some(FormPart::Form(form)), Some(record)) => form.validate(record, cx),
            _ => Vec::new(),
        }
    }

    fn validate_for(&self, button: Option<&str>, state: &T, cx: &PageContext<'_>) -> Vec<ValidationError> {
        match (self.inner().form_part(), self.draft.get(state)) {
            (Some(FormPart::Form(form)), Some(record)) => form.validate_for(button, record, cx),
            _ => Vec::new(),
        }
    }

    fn checks_dependents(&self) -> bool {
        matches!(self.inner().form_part(), Some(FormPart::Form(form)) if form.checks_dependents())
    }

    fn submit<'a>(&'a self, state: &'a mut T, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match (self.inner().form_part(), self.draft.get_mut(state)) {
            (Some(FormPart::Form(form)), Some(record)) => form.submit(record, cx),
            _ => Box::pin(std::future::ready(())),
        }
    }

    fn refuse<'a>(&'a self, state: &'a mut T, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match (self.inner().form_part(), self.draft.get_mut(state)) {
            (Some(FormPart::Form(form)), Some(record)) => form.refuse(record, cx),
            _ => Box::pin(std::future::ready(())),
        }
    }

    fn independent(&self) -> bool {
        matches!(self.inner().form_part(), Some(FormPart::Form(form)) if form.independent())
    }

    fn takes_inner_submits(&self) -> bool {
        matches!(self.inner().form_part(), Some(FormPart::Form(form)) if form.takes_inner_submits())
    }

    fn sent_twice(&self) -> SentTwice {
        match self.inner().form_part() {
            Some(FormPart::Form(form)) => form.sent_twice(),
            _ => SentTwice::default(),
        }
    }

    fn limits(&self) -> FormLimits {
        match self.inner().form_part() {
            Some(FormPart::Form(form)) => form.limits(),
            _ => FormLimits::default(),
        }
    }

    fn validates_as_typed(&self) -> bool {
        matches!(self.inner().form_part(), Some(FormPart::Form(form)) if form.validates_as_typed())
    }

    fn validated<'a>(&'a self, state: &'a mut T, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match (self.inner().form_part(), self.draft.get_mut(state)) {
            (Some(FormPart::Form(form)), Some(record)) => form.validated(record, cx),
            _ => Box::pin(std::future::ready(())),
        }
    }
}

/// A field of the record: it writes into the record, and the forms around it see what it is, one that takes files or
/// that takes at most so many characters (#384).
impl<T: Send + Sync, R: Send + Sync + 'static, F: 'static> Field<T> for OnDraft<'_, T, R, F> {
    fn always_required(&self) -> bool {
        matches!(self.inner().form_part(), Some(FormPart::Field(field)) if field.always_required())
    }

    /// Its place in the record, which the panel's validators check.
    fn bound_to(&self, state: &T) -> Option<String> {
        match (self.inner().form_part(), self.draft.get(state)) {
            (Some(FormPart::Field(field)), Some(record)) => field.bound_to(record),
            _ => None,
        }
    }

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

    fn keeps_input(&self) -> bool {
        !matches!(self.inner().form_part(), Some(FormPart::Field(field)) if !field.keeps_input())
    }
}

/// What a component of the record submits a form with, its state the record (#1154).
struct SubmitterOnDraft<'a, T, R, F>(FormSubmitter<'a, R>, &'a Within<T, R, F, R>);

impl<T: Send + Sync, R: Send + Sync + 'static, F: 'static> Submitter<T> for SubmitterOnDraft<'_, T, R, F> {
    fn validates(&self) -> bool {
        self.0.validates()
    }

    fn kept_input(&self) -> Option<Vec<String>> {
        self.0.kept_input()
    }

    fn form(&self) -> Option<String> {
        self.0.form()
    }

    fn form_handle(&self) -> Option<bails::Handle> {
        self.0.form_handle()
    }

    fn submit<'a>(&'a self, state: &'a mut T, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match self.1.get_mut(state) {
            Some(record) => self.0.submit(record, cx),
            None => Box::pin(std::future::ready(())),
        }
    }

    fn refuse<'a>(&'a self, state: &'a mut T, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match self.1.get_mut(state) {
            Some(record) => self.0.refuse(record, cx),
            None => Box::pin(std::future::ready(())),
        }
    }
}

impl<T: Send + Sync, R: Send + Sync + 'static, F: 'static> Submitter<T> for OnDraft<'_, T, R, F> {
    fn validates(&self) -> bool {
        match self.inner().form_part() {
            Some(FormPart::Button(button)) => button.validates(),
            _ => true,
        }
    }

    fn kept_input(&self) -> Option<Vec<String>> {
        match self.inner().form_part() {
            Some(FormPart::Button(button)) => button.kept_input(),
            _ => None,
        }
    }

    fn form(&self) -> Option<String> {
        match self.inner().form_part() {
            Some(FormPart::Button(button)) => button.form(),
            _ => None,
        }
    }

    fn form_handle(&self) -> Option<bails::Handle> {
        match self.inner().form_part() {
            Some(FormPart::Button(button)) => button.form_handle(),
            _ => None,
        }
    }

    fn submit<'a>(&'a self, state: &'a mut T, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match (self.inner().form_part(), self.draft.get_mut(state)) {
            (Some(FormPart::Button(button)), Some(record)) => button.submit(record, cx),
            _ => Box::pin(std::future::ready(())),
        }
    }

    fn refuse<'a>(&'a self, state: &'a mut T, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match (self.inner().form_part(), self.draft.get_mut(state)) {
            (Some(FormPart::Button(button)), Some(record)) => button.refuse(record, cx),
            _ => Box::pin(std::future::ready(())),
        }
    }
}

/// The form of the dialog that asks whether to delete a record: the question, «Delete» and «Cancel».
struct ConfirmForm<'a, T, P: Records> {
    crud: &'a Panel<T, P>,
    form: Box<dyn Component<T> + 'a>,
}

impl<'a, T, P> ConfirmForm<'a, T, P>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
{
    fn new(crud: &'a Panel<T, P>) -> Self {
        let state = Arc::clone(&crud.state);
        let form = Form::new(crud_view::delete::Confirm {
            messages: FeedbackPanel::within_parent(),
            question: Question(crud),
            yes: look::dressed(
                Button::new(|_: &mut T, _: &mut EventContext<'_>| {}),
                &[Part::BUTTON, Part::BUTTON_DANGER],
            ),
            no: look::dressed(
                Link::new(move |state_: &mut T, cx: &mut EventContext<'_>| {
                    // `<panel>:delete:confirm:no`
                    let crud = cx.around(DELETE);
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
impl<T, P: Records> WithChildren for ConfirmForm<'_, T, P> {
    type Children = crud_view::delete::Confirm<(), (), (), ()>;
}

impl<T, P> Component<T> for ConfirmForm<'_, T, P>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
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

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.form.child_ids(markup)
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
            let crud = cx.around(DELETE);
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

impl<T, P> FormHandler<T> for ConfirmForm<'_, T, P>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
{
    fn validate(&self, _state: &T, _cx: &PageContext<'_>) -> Vec<ValidationError> {
        Vec::new()
    }

    fn submit<'a>(&'a self, _state: &'a mut T, _cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        Box::pin(std::future::ready(()))
    }

    /// A form around the panel leaves the question alone (#163): only «Delete» submits it.
    fn independent(&self) -> bool {
        true
    }
}

/// The question before deleting a record, which names it if the panel names records.
struct Question<'a, T, P: Records>(&'a Panel<T, P>);

impl<T, P> Component<T> for Question<'_, T, P>
where
    T: Send + Sync,
    P: Records,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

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
        let editing = CrudState {
            editing: Some(Editing {
                key: None,
                version: 0,
                name: None,
                draft: (),
            }),
            ..CrudState::default()
        };
        let fields_as_a_whole: Option<&[&str]> = Some(&[]);
        for probe in Probe::ALL {
            for key_fields in [None, fields_as_a_whole] {
                let wrapper = OnDraft {
                    draft: &draft,
                    child: Child::owned(Box::new(probe), Markup::empty()),
                    fixed: false,
                    key_fields,
                };
                probe.assert_forwarded_by(&wrapper, &editing);
            }
        }
    }

    #[test]
    fn a_configure_hook_does_not_enable_a_fixed_field_of_the_key() {
        let state: Arc<dyn Lens<CrudState<()>, Target = CrudState<()>>> = Arc::new(Whole);
        let draft = Within::new(
            &state,
            |crud| crud.editing.as_ref().map(|editing| &editing.draft),
            |crud| crud.editing.as_mut().map(|editing| &mut editing.draft),
        );
        let editing = CrudState {
            editing: Some(Editing {
                key: Some("1".to_owned()),
                version: 0,
                name: None,
                draft: (),
            }),
            ..CrudState::default()
        };
        let enabled = |fixed| {
            let field = Label::new(Constant(1)).on_configure(|(): &(), configure| configure.set_enabled(true));
            let wrapper = OnDraft {
                draft: &draft,
                child: Child::owned(Box::new(field), Markup::empty()),
                fixed,
                key_fields: None,
            };
            bails::configure::of(&wrapper, "key", &editing).is_enabled()
        };
        assert_eq!((enabled(false), enabled(true)), (true, false));
    }

    #[test]
    fn the_panel_s_template_has_its_parts() {
        let ids: Vec<&str> = <CrudView<(), (), (), (), (), (), ()> as Template>::markup()
            .children()
            .map(Markup::id)
            .collect();
        assert_eq!(
            ids,
            [TOOLBAR, MESSAGES, EDIT, DELETE, PREFIX, EDIT_FLOATING, DELETE_FLOATING]
        );
        let form: Vec<&str> = part_markup(EDIT)
            .find(EDIT_FORM)
            .expect("the dialog has its form")
            .children()
            .map(Markup::id)
            .collect();
        assert_eq!(form, [MESSAGES, FIELDS, "cancel", "save"]);
    }
}
