//! The data table of Advanced Widgets (#62): drawn in the browser by `@antilia/core` (`data-table.ts`), its rows read
//! as JSON from the table's own resource, a page at a time, from a [`DataProvider`].
//!
//! An [`AntiliaTable`] keeps what it shows in the page's state, in a [`TableState`] it reaches through a lens: the
//! page shown, the sort and the filter, as the core's [`bails::table::TableState`] keeps them, with its limits, and the
//! selected rows. Its rows are never stored: its provider reads them for each request, and only the page shown. A page
//! switches between it and Bails' own [`DataTable`](bails::table::DataTable) without changing its state (#135): the
//! core's table shows the core's part of a [`TableState`], and an `AntiliaTable` whose rows are not selected keeps its
//! state in the core's as well ([`AsTableState`]). Each sorts by its own columns' keys: the rows come in the state's
//! sort when one of the table's columns sorts by its key, and in the provider's own order when none does, as when the
//! core's table sorted them by a key of its own, or the column that sorted them is gone since (#151).
//!
//! # Columns
//!
//! The table's columns are written in its HTML, each an element with a `bails:id` of its own whose content is the
//! template of its cells, as Advanced Widgets writes them: `{{name}}` is the row's field `name`, escaped, `{{{html}}}`
//! the field as it is, `{{@number}}` the row's number, and an element with `data-dt-action="<action>"` sends a row's
//! action. The element's `class` is the cells' CSS class, and its `data-footer` the template of the column's cell in
//! the footer row. A `<bails:message>` in a template is the table's text (#11).
//!
//! ```html
//! <table bails:id="people">
//!   <td bails:id="name" class="name">{{name}}</td>
//!   <td bails:id="email">{{email}}</td>
//!   <td bails:id="greet"><button type="button" data-dt-action="greet"><bails:message key="greet"/></button></td>
//! </table>
//! ```
//!
//! The `#[template]` macro writes a struct for the columns, as for any element with nested ids, which the table
//! takes ([`AntiliaTable::columns`]), with a [`Column`] of the table's rows at each id: the fields of the row its
//! cells use, [`fields!`](crate::fields), which fails the build when the row has no such field, and the key its header
//! sorts the rows by, if it does. A column of other rows than the table's does not compile either. The table renders
//! the element's content itself: its navigation, the row of headers, which its columns write, its rows, which the
//! browser fills, and its footer, whose templates are filled with what the table's [`Footer`] gives, such as totals.
//!
//! ```ignore
//! #[template("people.html")]
//! struct PeopleView;
//!
//! let view = PeopleView {
//!     people: AntiliaTable::new(People, lens!(Shown => people)).columns(people_view::People {
//!         name: Column::new(fields!(Person: name)).sortable("name"),
//!         email: Column::new(fields!(Person: email)),
//!         greet: Column::new(fields!(Person: name)),
//!     }),
//! };
//! ```
//!
//! # Rows
//!
//! The table's element is the widget `data-table` ([`DataTable`]), with its options in `data-antilia-options`
//! ([`DataTableConfig`]), whose `dataUrl` is the URL of the table's resource `rows` (#27) without the token of the
//! state: `/orders?r=orders.rows`. The browser side adds the token the page has when it loads the rows,
//! `&s=<state token>`, so they are those of the state as the page's last event left it. A `GET` there answers with
//! [`DataTableData`]: the rows of the page the state shows, the last one when the state's is past it, each with its
//! key, its number, whether it is selected and its data, the row serialized with `serde`; how many rows the filter
//! keeps; the page; and what the navigation tells ([`Navigation`]). With `more=true` it answers with the rows after
//! those the browser shows, for an infinite table: from `first`, or from the end of the state's page without it.
//!
//! # Actions
//!
//! A click on an element of a row with `data-dt-action="<action>"` sends the table's event `action`, with the fields
//! `action` and `key`, the row's key, to the URL of the table's `data-bails-on-action`. The table finds the row with
//! its provider's [`row`](DataProvider::row), which gives it only when the user may see it, and runs the
//! [action's handler](AntiliaTable::action) with it. A row the provider does not give, or an action that
//! [`RowActions`] leave out of the row or disable on it, is refused. Actions keep the page (#10): the handler adds what
//! to update, and [`reload`] loads the table's rows again.
//!
//! The actions whose names start with `_` are the table's own. `_antilia-select` and `_antilia-deselect` select a row
//! and leave it unselected, `_antilia-select-page` and `_antilia-deselect-page` the rows of the page (of an infinite
//! table, the first `shown` rows, a field the browser sends): the selection, one row or many ([`Selection`]), is kept
//! in the [`TableState`]. `_bails-first`, `_bails-previous`, `_bails-next` and `_bails-last`, the buttons of the
//! navigation, show another page and load its rows; `_bails-sort:<key>`, a sortable column's header, sorts the rows
//! by the column's key, up and then down, and renders the table again. The key comes from the browser: one that none
//! of the table's columns sorts by ([`Column::sortable`]) is refused, as an action the table does not have, and
//! reaches neither the state nor the provider (#151).
//!
//! # Texts
//!
//! The table's texts are the widgets' (`antilia-table-…`), which the application adds to its own with
//! [`WidgetTextsExt::widget_texts`](crate::WidgetTextsExt::widget_texts), and its headers', which it writes: the text
//! with the id of each column, `name`, found as any text of the table (#11), `people-name` before `name` in a
//! template's bundle.

mod column;
mod json;
mod state;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::future::{Future, ready};
use std::marker::PhantomData;
use std::str::FromStr;

use bails::ajax::EVENT_ATTRIBUTE_PREFIX;
use bails::asset::Asset;
use bails::data::{DataProvider, Query, Sort};
use bails::markup::Node;
use bails::table::last_page;
use bails::{
    Answer, Args, BoxFuture, Component, ComponentPath, EachChild, Error, ErrorKind, Event, EventContext, Head,
    HtmlWriter, Keyed, Lens, Markup, Model, PageContext, Params, RenderContext, ResourceContext, Result, TrustedHtml,
    WithChildren,
};
use serde::Serialize;
use serde_json::json;

use crate::look::{Look, Part, WidgetLook};
use crate::{Widget, assets};

pub use column::{Column, Fields, Headers};
pub use json::{DataTableColumn, DataTableConfig, DataTableData, DataTableRow, Navigation, Selection};
pub use state::{AsTableState, TableState};

/// The table's resource that answers with its rows: `?r=<path>.rows`.
pub const ROWS_RESOURCE: &str = "rows";

/// The table's event that a row's action sends, with the fields [`ACTION_FIELD`] and [`KEY_FIELD`].
pub const ACTION_EVENT: &str = "action";

/// The field of the [`ACTION_EVENT`] that names the action.
pub const ACTION_FIELD: &str = "action";

/// The field of the [`ACTION_EVENT`] that holds the key of the action's row.
pub const KEY_FIELD: &str = "key";

/// The field of an infinite table's `_antilia-select-page` and `_antilia-deselect-page` that holds how many rows the
/// browser shows.
pub const SHOWN_FIELD: &str = "shown";

/// The action that selects a row.
pub const SELECT_ACTION: &str = "_antilia-select";

/// The action that leaves a row unselected.
pub const DESELECT_ACTION: &str = "_antilia-deselect";

/// The action that selects the rows of the page.
pub const SELECT_PAGE_ACTION: &str = "_antilia-select-page";

/// The action that leaves the rows of the page unselected.
pub const DESELECT_PAGE_ACTION: &str = "_antilia-deselect-page";

/// The action that shows the first page.
pub const FIRST_PAGE_ACTION: &str = "_bails-first";

/// The action that shows the page before the one shown.
pub const PREVIOUS_PAGE_ACTION: &str = "_bails-previous";

/// The action that shows the page after the one shown.
pub const NEXT_PAGE_ACTION: &str = "_bails-next";

/// The action that shows the last page.
pub const LAST_PAGE_ACTION: &str = "_bails-last";

/// The start of the action that sorts the rows by a column's key: `_bails-sort:<key>`.
pub const SORT_ACTION_PREFIX: &str = "_bails-sort:";

/// The start of the names of the table's own actions, which the application's may not take.
pub const RESERVED_ACTION_PREFIX: &str = "_";

/// The table's name as a widget: `data-antilia="data-table"`.
pub const NAME: &str = "data-table";

/// The rows a page shows when the table is not told otherwise.
const ROWS_PER_PAGE: u64 = 20;

/// The parameter of a resource's URL that holds the token of the page's state (`docs/ajax-protocol.md`).
const STATE_PARAM: &str = "s";

/// The handler of a row's action.
type ActionHandler<S, R> = dyn Fn(&mut S, &R, &mut EventContext<'_>) + Send + Sync;

/// The actions of the rows, with their names.
type Actions<S, R> = Vec<(Cow<'static, str>, Box<ActionHandler<S, R>>)>;

/// What [`AntiliaTable::row_actions`] asks of each row.
type RowActionsFn<R> = dyn Fn(&R) -> RowActions + Send + Sync;

/// What a component built on the table adds to it when it renders it: the CRUD panel its actions (#155).
pub(crate) struct Extras {
    /// A CSS class of the table's element.
    pub(crate) class: &'static str,
    /// A column after those of the table's HTML: its CSS class, the text of its header and the template of its
    /// cells.
    pub(crate) column: (&'static str, String, String),
    /// The CSS class of a hidden row the table's body holds until the browser draws the rows: `@antilia/core` replaces
    /// the rows of the body with those it draws, none too, so a style sheet tells by it whether the table started.
    /// Until Advanced Widgets marks a table that started (reiern70/advanced-widgets#205).
    pub(crate) waiting: &'static str,
}

/// The data of a table's footer row, which the columns' footer templates are filled with (`data-footer`): the totals
/// of the rows a filter keeps, say, read from the database as a [`DataProvider`] reads the rows.
pub trait Footer<F>: Send + Sync {
    /// The footer's data for the rows `filter` keeps, `count` of them, as JSON.
    fn footer(
        &self,
        filter: &F,
        count: u64,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<serde_json::Value>> + Send;
}

/// A [`Footer`] the table keeps, whose future is boxed.
trait BoxedFooter<F>: Send + Sync {
    fn footer<'a>(
        &'a self,
        filter: &'a F,
        count: u64,
        cx: &'a PageContext<'a>,
    ) -> BoxFuture<'a, Result<serde_json::Value>>;
}

impl<F: Sync, T: Footer<F>> BoxedFooter<F> for T {
    fn footer<'a>(
        &'a self,
        filter: &'a F,
        count: u64,
        cx: &'a PageContext<'a>,
    ) -> BoxFuture<'a, Result<serde_json::Value>> {
        Box::pin(Footer::footer(self, filter, count, cx))
    }
}

/// The data table as a widget: its name, its options and the script and style sheets that draw it. An
/// [`AntiliaTable`] writes its element.
#[derive(Debug)]
pub struct DataTable;

impl Widget for DataTable {
    const NAME: &'static str = NAME;
    type Options = DataTableConfig;

    fn script() -> &'static Asset {
        &assets::DATA_TABLE_JS
    }

    fn styles() -> Vec<&'static Asset> {
        vec![&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::DATA_TABLE_CSS]
    }
}

/// Loads the rows of the table at `path` again, once the Ajax answer of the event is applied, and scrolls them back
/// to the first: after a handler changed what the table shows, its filter or its page, or the rows themselves. The
/// browser reads them for the state as the event leaves it. The table's own actions that change its page do it.
pub fn reload(cx: &mut EventContext<'_>, path: &str) {
    let id = format!("{}{path}", ComponentPath::MARKUP_ID_PREFIX);
    crate::call::<DataTable>(cx, "reload", vec![json!(id), json!({ "top": true })]);
}

/// The data table of Advanced Widgets, whose rows `P` gives: see the [module](self).
///
/// ```
/// use std::borrow::Borrow;
///
/// use bails::data::{DataProvider, Query};
/// use bails::{EachChild, EventContext, Keyed, PageContext, Result, lens};
/// use antilia_widgets::fields;
/// use antilia_widgets::table::{AntiliaTable, Column, RowActions, Selection, TableState};
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Clone, Serialize)]
/// struct Order {
///     id: u32,
///     customer: String,
///     paid: bool,
/// }
///
/// impl Keyed for Order {
///     type Key = u32;
///
///     fn key(&self) -> u32 {
///         self.id
///     }
/// }
///
/// struct Orders;
///
/// impl DataProvider for Orders {
///     type Row = Order;
///     type Filter = ();
///     # async fn count(&self, _filter: &(), _cx: &PageContext<'_>) -> Result<u64> { Ok(0) }
///     # async fn rows(&self, _query: &Query<'_, ()>, _cx: &PageContext<'_>) -> Result<Vec<Order>> { Ok(vec![]) }
///     # async fn row(&self, _id: &u32, _cx: &PageContext<'_>) -> Result<Option<Order>> { Ok(None) }
///     // count, rows and row read the database.
/// }
///
/// #[derive(Serialize, Deserialize)]
/// struct Shown {
///     orders: TableState,
///     paid: Vec<u32>,
/// }
///
/// // What `#[template]` writes for <table bails:id="orders"><td bails:id="customer">{{customer}}</td>
/// //   <td bails:id="pay"><button type="button" data-dt-action="pay">Pay</button></td></table>
/// struct OrdersColumns<Customer, Pay> {
///     customer: Customer,
///     pay: Pay,
/// }
///
/// // And its children by id, each as what it borrows as, as the table asks for its columns, to know their keys.
/// impl<T: ?Sized, Customer: Borrow<T>, Pay: Borrow<T>> EachChild<T> for OrdersColumns<Customer, Pay> {
///     fn each_child<'a>(&'a self, visit: &mut dyn FnMut(&'static str, &'a T)) {
///         visit("customer", self.customer.borrow());
///         visit("pay", self.pay.borrow());
///     }
/// }
///
/// let table = AntiliaTable::new(Orders, lens!(Shown => orders))
///     .columns(OrdersColumns {
///         customer: Column::new(fields!(Order: customer)).sortable("customer"),
///         pay: Column::new(fields!(Order: paid)),
///     })
///     .rows_per_page(50)
///     .selection(Selection::Many)
///     .action("pay", |shown: &mut Shown, order: &Order, _cx: &mut EventContext<'_>| {
///         shown.paid.push(order.id);
///     })
///     .row_actions(|order: &Order| if order.paid { RowActions::new().hide("pay") } else { RowActions::new() });
/// # let _: &dyn bails::Component<Shown> = &table;
/// ```
pub struct AntiliaTable<S, P: DataProvider, C = ()> {
    provider: P,
    state: Box<dyn Lens<S, Target = Kept<P::Filter>>>,
    columns: C,
    rows_per_page: u64,
    selection: Selection,
    infinite: bool,
    actions: Actions<S, P::Row>,
    row_actions: Option<Box<RowActionsFn<P::Row>>>,
    footer: Option<Box<dyn BoxedFooter<P::Filter>>>,
    look: WidgetLook<S>,
}

impl<S: 'static, P: DataProvider> AntiliaTable<S, P> {
    /// A table of the rows `provider` gives, which keeps what it shows in the [`TableState`] that `state` points at,
    /// or in the core's [`bails::table::TableState`], which keeps no selection ([`AsTableState`]); no columns yet,
    /// twenty rows a page, none selectable, and no actions.
    pub fn new<T>(provider: P, state: impl Lens<S, Target = T> + 'static) -> Self
    where
        T: AsTableState<Filter = P::Filter> + 'static,
    {
        Self {
            provider,
            state: Box::new(KeptIn(state, PhantomData)),
            columns: (),
            rows_per_page: ROWS_PER_PAGE,
            selection: Selection::None,
            infinite: false,
            actions: Vec::new(),
            row_actions: None,
            footer: None,
            look: WidgetLook::default(),
        }
    }
}

impl<S, P: DataProvider, C> AntiliaTable<S, P, C> {
    /// The same table, with the columns of its HTML: the struct that the `#[template]` macro writes for the table's
    /// element, with a [`Column`] of the table's rows for each, which the table visits as columns
    /// ([`EachChild`]). A struct with anything else than columns of the table's rows makes no table:
    ///
    /// ```compile_fail
    /// # use bails::data::{DataProvider, Query};
    /// # use bails::{Component, Keyed, Label, PageContext, Result, lens};
    /// # use antilia_widgets::fields;
    /// # use antilia_widgets::table::{AntiliaTable, Column, TableState};
    /// # #[derive(Clone, serde::Serialize)] struct Order { id: u32 }
    /// # impl Keyed for Order { type Key = u32; fn key(&self) -> u32 { self.id } }
    /// # struct Orders;
    /// # impl DataProvider for Orders {
    /// #     type Row = Order;
    /// #     type Filter = ();
    /// #     async fn count(&self, _: &(), _: &PageContext<'_>) -> Result<u64> { Ok(0) }
    /// #     async fn rows(&self, _: &Query<'_, ()>, _: &PageContext<'_>) -> Result<Vec<Order>> { Ok(vec![]) }
    /// #     async fn row(&self, _: &u32, _: &PageContext<'_>) -> Result<Option<Order>> { Ok(None) }
    /// # }
    /// # struct Shown { orders: TableState }
    /// # #[bails::template("tests/templates/kept.html")] struct KeptView;
    /// let table = AntiliaTable::new(Orders, lens!(Shown => orders)).columns(kept_view::People {
    ///     name: Label::new(|_: &Shown| "a label"),
    /// });
    /// let _: &dyn Component<Shown> = &table;
    /// ```
    pub fn columns<D>(self, columns: D) -> AntiliaTable<S, P, D> {
        AntiliaTable {
            provider: self.provider,
            state: self.state,
            columns,
            rows_per_page: self.rows_per_page,
            selection: self.selection,
            infinite: self.infinite,
            actions: self.actions,
            row_actions: self.row_actions,
            footer: self.footer,
            look: self.look,
        }
    }

    /// Fills the columns' footer templates with the data `footer` gives for the rows the filter keeps, each time the
    /// rows load.
    pub fn footer(mut self, footer: impl Footer<P::Filter> + 'static) -> Self {
        self.footer = Some(Box::new(footer));
        self
    }

    /// Shows `rows` rows a page, at least one; and loads as many more at a time when the table is
    /// [infinite](Self::infinite).
    pub fn rows_per_page(mut self, rows: u64) -> Self {
        self.rows_per_page = rows.max(1);
        self
    }

    /// The same table, whose parts the server writes, as the table itself, its navigation, its checkboxes and its
    /// footer, take the classes of the look `look` gives from the page's state: `table table-hover` for the table in
    /// Bootstrap's. They take [the look around it](Look::around) without it (#301). The browser draws the rows in the
    /// look of the element around the table, a [`Styled`](crate::Styled) one's.
    pub fn look(mut self, look: impl Model<S, Value = Look> + 'static) -> Self {
        self.look = WidgetLook::of(look);
        self
    }

    /// Lets `selection` rows be selected: none, the default, one at a time, or many.
    pub fn selection(mut self, selection: Selection) -> Self {
        self.selection = selection;
        self
    }

    /// Shows the rows in one list that grows by the next page of them when the user scrolls to its end, instead of a
    /// page at a time, with no navigation.
    pub fn infinite(mut self) -> Self {
        self.infinite = true;
        self
    }

    /// Runs `handler` with the state, the row and the event's context when the action `action` of a row is clicked:
    /// an element of the row with `data-dt-action="<action>"`. The row is the one its key names, as the provider's
    /// [`row`](DataProvider::row) gives it. In place of a handler the action had.
    ///
    /// # Panics
    ///
    /// When `action` is empty, or starts with [`RESERVED_ACTION_PREFIX`], the table's own: a mistake of the code.
    pub fn action<F>(mut self, action: impl Into<Cow<'static, str>>, handler: F) -> Self
    where
        F: Fn(&mut S, &P::Row, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        let action = action.into();
        assert!(
            !action.is_empty() && !action.starts_with(RESERVED_ACTION_PREFIX),
            "`{action}` cannot be the name of a row's action: it is empty, or the table's own"
        );
        self.actions.retain(|(other, _)| *other != action);
        self.actions.push((action, Box::new(handler)));
        self
    }

    /// Leaves out of each row, or disables on it, the actions `actions` gives for it: the browser takes their elements
    /// out of the row or disables them, and the table refuses them for the row.
    pub fn row_actions<F>(mut self, actions: F) -> Self
    where
        F: Fn(&P::Row) -> RowActions + Send + Sync + 'static,
    {
        self.row_actions = Some(Box::new(actions));
        self
    }

    /// The table's state in `state`; an internal error when the lens points at nothing.
    fn table<'s>(&self, state: &'s S) -> Result<&'s Kept<P::Filter>> {
        self.state.get(state).ok_or_else(missing_state)
    }

    /// The table's state in `state`, to change; an internal error when the lens points at nothing.
    fn table_mut<'s>(&self, state: &'s mut S) -> Result<&'s mut Kept<P::Filter>> {
        self.state.get_mut(state).ok_or_else(missing_state)
    }

    /// The table's state with its selection, to change: an internal error when the lens points at nothing, or at a
    /// state that keeps no selection.
    fn selection_mut<'s>(&self, state: &'s mut S) -> Result<&'s mut TableState<P::Filter>> {
        self.table_mut(state)?.selection_mut().ok_or_else(no_selection)
    }

    /// The actions left out of `row` and disabled on it.
    fn actions_of(&self, row: &P::Row) -> RowActions {
        self.row_actions
            .as_ref()
            .map(|actions| actions(row))
            .unwrap_or_default()
    }
}

fn missing_state() -> Error {
    Error::new(ErrorKind::Internal, "the lens of the table's state points at nothing")
}

fn no_selection() -> Error {
    Error::new(
        ErrorKind::Internal,
        "the table's rows may be selected, but it keeps its state in the core's `bails::table::TableState`, which \
         keeps no selection: keep it in a `antilia_widgets::table::TableState`",
    )
}

/// What an [`AntiliaTable`] keeps its state in, whichever it is.
type Kept<F> = dyn AsTableState<Filter = F> + 'static;

/// The lens of an [`AntiliaTable`]'s state, `L`, to what it keeps the state in, `T`, whichever it is.
struct KeptIn<L, T>(L, PhantomData<fn() -> T>);

impl<S, L, T> Lens<S> for KeptIn<L, T>
where
    L: Lens<S, Target = T>,
    T: AsTableState + 'static,
{
    type Target = Kept<T::Filter>;

    fn get<'s>(&self, state: &'s S) -> Option<&'s Self::Target> {
        self.0.get(state).map(|kept| kept as &Self::Target)
    }

    fn get_mut<'s>(&self, state: &'s mut S) -> Option<&'s mut Self::Target> {
        self.0.get_mut(state).map(|kept| kept as &mut Self::Target)
    }
}

impl<S, P: DataProvider, C> WithChildren for AntiliaTable<S, P, C> {
    type Children = C;
}

impl<S, P, C> AntiliaTable<S, P, C>
where
    S: Send + Sync,
    P: DataProvider,
    P::Row: Serialize,
    <P::Row as Keyed>::Key: FromStr,
    C: EachChild<Column<P::Row>> + Send + Sync,
{
    /// Renders the table, with what `extras` adds to it.
    pub(crate) fn render_with(
        &self,
        markup: &Markup,
        state: &S,
        extras: Option<&Extras>,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let id = cx.markup_id(markup).ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                format!("an AntiliaTable needs an element of its own, at {}", markup.location()),
            )
        })?;
        let own = cx.path().markup_id();
        if id != own {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the element of an AntiliaTable has the id of its path, `{own}`, which the calls that reload it \
                     name; its HTML gives it `{id}` at {}",
                    markup.location()
                ),
            ));
        }
        let kept = self.table(state)?;
        if self.selection != Selection::None && kept.selection().is_none() {
            return Err(no_selection());
        }
        let table = kept.table();
        let cells = self.cells(markup, cx)?;
        let look = self.look.get(state, cx);
        let options = self.options(id, &cells, extras, &look, cx)?;
        // The content is written apart first, as the version of the element is a hash of it too.
        let page = std::mem::take(cx.out());
        let written = self.content(&cells, table, extras, &look, cx);
        let content = std::mem::replace(cx.out(), page).into_string();
        written?;
        crate::mark_versioned::<DataTable>(cx, &options, &content)?;
        cx.append_attribute("class", &look.classes(&[Part::TABLE]), " ");
        if let Some(extras) = extras {
            cx.append_attribute("class", extras.class, " ");
        }
        if cx.is_enabled() {
            let url = cx.event_url(ACTION_EVENT);
            cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{ACTION_EVENT}"), &url);
        }
        cx.open_tag(markup);
        cx.out().trusted(&TrustedHtml::trust(content));
        cx.close_tag(markup);
        Ok(())
    }

    /// The answer of the resource `rows`: see the [module](self).
    async fn rows(&self, params: &Params, state: &S, cx: &ResourceContext<'_>) -> Result<Answer> {
        let kept = self.table(state)?;
        let table = kept.table();
        let page_cx = cx.page_context();
        let per_page = self.rows_per_page;
        let count = self.provider.count(table.filter(), &page_cx).await?;
        let page = table.page_shown(count, per_page);
        let first = if params.get("more") == Some("true") {
            match params.get("first") {
                Some(first) => first
                    .parse()
                    .map_err(|_| Error::new(ErrorKind::BadRequest, format!("`{first}` is no row's place")))?,
                None => page.saturating_add(1).saturating_mul(per_page),
            }
        } else {
            page.saturating_mul(per_page)
        };
        let query = Query::new(first, per_page, self.sort_of(table), table.filter());
        let rows = self.provider.rows(&query, &page_cx).await?;

        let mut data = Vec::with_capacity(rows.len());
        for (number, row) in (first.saturating_add(1)..).zip(&rows) {
            let key = row.key().to_string();
            let RowActions { hidden, disabled } = self.actions_of(row);
            let mut reasons = BTreeMap::new();
            for (action, reason) in disabled {
                let reason = if reason.is_empty() { reason } else { cx.text(&reason)? };
                reasons.insert(action, reason);
            }
            data.push(DataTableRow {
                selected: kept.selection().is_some_and(|kept| kept.selected().contains(&key)),
                key,
                number,
                data: row,
                hidden_actions: hidden,
                disabled_actions: reasons,
            });
        }
        let navigation = if self.infinite {
            None
        } else {
            let label = match u64::try_from(data.len()) {
                Ok(shown) if shown > 0 => {
                    let args = Args::new()
                        .with("from", first.saturating_add(1))
                        .with("to", first.saturating_add(shown))
                        .with("of", count);
                    cx.text_with("antilia-table-rows", &args)?
                }
                _ => cx.text("antilia-table-no-rows")?,
            };
            Some(Navigation {
                label,
                page,
                pages: count.div_ceil(per_page),
            })
        };
        let footer = match &self.footer {
            Some(footer) => Some(footer.footer(table.filter(), count, &page_cx).await?),
            None => None,
        };
        Answer::json(&DataTableData {
            rows: data,
            item_count: Some(count),
            current_page: Some(page),
            top: false,
            footer,
            navigation,
        })
    }

    /// Handles the event `action`: see the [module](self).
    async fn act(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        cx.keep_page();
        let fields = event.form();
        let action = fields
            .get(ACTION_FIELD)
            .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the table's event names no action"))?;
        let key = fields.get(KEY_FIELD).filter(|key| !key.is_empty());
        match action {
            SELECT_ACTION | DESELECT_ACTION => {
                let key = key.ok_or_else(|| no_key(action))?;
                self.select_row(action == SELECT_ACTION, parse_key::<P>(key)?, state, &cx.page_context())
                    .await
            }
            SELECT_PAGE_ACTION | DESELECT_PAGE_ACTION => {
                let shown =
                    match fields.get(SHOWN_FIELD) {
                        Some(shown) => Some(shown.parse().map_err(|_| {
                            Error::new(ErrorKind::BadRequest, format!("`{shown}` is no number of rows"))
                        })?),
                        None => None,
                    };
                self.select_page(action == SELECT_PAGE_ACTION, shown, state, &cx.page_context())
                    .await
            }
            FIRST_PAGE_ACTION | PREVIOUS_PAGE_ACTION | NEXT_PAGE_ACTION | LAST_PAGE_ACTION if !self.infinite => {
                self.turn(action, state, cx).await
            }
            _ if action.starts_with(SORT_ACTION_PREFIX) => self.sort(&action[SORT_ACTION_PREFIX.len()..], state, cx),
            // The table's other own actions, as closing its overlay, are the browser's business for now.
            _ if action.starts_with(RESERVED_ACTION_PREFIX) => Ok(()),
            _ => {
                let Some((_, handler)) = self.actions.iter().find(|(own, _)| own == action) else {
                    return Err(Error::new(
                        ErrorKind::NotFound,
                        format!("the table has no action `{action}`"),
                    ));
                };
                let key = key.ok_or_else(|| no_key(action))?;
                let row = self
                    .provider
                    .row(&parse_key::<P>(key)?, &cx.page_context())
                    .await?
                    .ok_or_else(|| {
                        Error::new(
                            ErrorKind::NotFound,
                            format!("the table has no row `{key}`, or the user may not see it"),
                        )
                    })?;
                if !self.actions_of(&row).allows(action) {
                    return Err(Error::new(
                        ErrorKind::Forbidden,
                        format!("the action `{action}` is left out of row `{key}` or disabled on it"),
                    ));
                }
                handler(state, &row, cx);
                Ok(())
            }
        }
    }

    /// Selects the row with `key`, or leaves it unselected. A row the provider does not give is not selected.
    async fn select_row(
        &self,
        select: bool,
        key: <P::Row as Keyed>::Key,
        state: &mut S,
        cx: &PageContext<'_>,
    ) -> Result<()> {
        if self.selection == Selection::None {
            return Ok(());
        }
        if !select {
            self.selection_mut(state)?.deselect(&key);
            return Ok(());
        }
        if self.provider.row(&key, cx).await?.is_none() {
            return Ok(());
        }
        let table = self.selection_mut(state)?;
        if self.selection == Selection::One {
            table.clear_selection();
        }
        table.select(&key);
        Ok(())
    }

    /// Selects the rows of the page shown, or leaves them unselected: of an infinite table, the first `shown` rows.
    async fn select_page(&self, select: bool, shown: Option<u64>, state: &mut S, cx: &PageContext<'_>) -> Result<()> {
        if self.selection != Selection::Many {
            return Ok(());
        }
        let table = self.table(state)?.table();
        let query = if self.infinite {
            Query::new(
                0,
                shown.unwrap_or(self.rows_per_page),
                self.sort_of(table),
                table.filter(),
            )
        } else {
            let count = self.provider.count(table.filter(), cx).await?;
            let first = table
                .page_shown(count, self.rows_per_page)
                .saturating_mul(self.rows_per_page);
            Query::new(first, self.rows_per_page, self.sort_of(table), table.filter())
        };
        let rows = self.provider.rows(&query, cx).await?;
        let table = self.selection_mut(state)?;
        for row in &rows {
            if select {
                table.select(&row.key());
            } else {
                table.deselect(&row.key());
            }
        }
        Ok(())
    }

    /// Shows the page `action` asks for, among the pages the rows the filter keeps fill, and loads its rows.
    async fn turn(&self, action: &str, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let table = self.table(state)?.table();
        let count = self.provider.count(table.filter(), &cx.page_context()).await?;
        let last = last_page(count, self.rows_per_page);
        let page = table.page_shown(count, self.rows_per_page);
        let page = match action {
            FIRST_PAGE_ACTION => 0,
            PREVIOUS_PAGE_ACTION => page.saturating_sub(1),
            NEXT_PAGE_ACTION => page.saturating_add(1).min(last),
            _ => last,
        };
        self.table_mut(state)?.table_mut().set_page(page);
        let path = cx.path().as_str().to_owned();
        reload(cx, &path);
        Ok(())
    }

    /// Sorts the rows by `key`, a sortable column's, up and then down, from the first page, and renders the table
    /// again with its headers telling so. The key comes from the browser: one that none of the table's columns sorts
    /// by is refused, and reaches neither the state nor the provider (#151).
    fn sort(&self, key: &str, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        if !self.sorts_by(key) {
            return Err(Error::new(
                ErrorKind::NotFound,
                format!("the table has no column that sorts its rows by `{key}`"),
            ));
        }
        self.table_mut(state)?.table_mut().sort_by(key);
        let path = cx.path().as_str().to_owned();
        cx.add(path);
        Ok(())
    }

    /// The column at `id` in the table's HTML.
    pub(crate) fn column(&self, id: &str) -> Option<&Column<P::Row>> {
        let mut found = None;
        self.columns.each_child(&mut |own, column| {
            if own == id {
                found = Some(column);
            }
        });
        found
    }

    /// Whether one of the table's columns sorts the rows by `key`.
    fn sorts_by(&self, key: &str) -> bool {
        let mut sorts = false;
        self.columns
            .each_child(&mut |_, column| sorts |= column.sort() == Some(key));
        sorts
    }

    /// The order of the rows that `table` asks for, when one of the table's columns sorts them so; else `None`, the
    /// provider's own order. The state may keep a key that none of them has: another table's that shares the state,
    /// or one from before the table's code changed (#151).
    fn sort_of<'t>(&self, table: &'t bails::table::TableState<P::Filter>) -> Option<&'t Sort> {
        table.sort().filter(|sort| self.sorts_by(&sort.key))
    }

    /// The columns of the table's HTML, in its order, each with its component.
    fn cells<'m>(&'m self, markup: &'m Markup, cx: &RenderContext<'_>) -> Result<Vec<Cells<'m, P::Row>>> {
        let mut cells = Vec::new();
        for node in markup.body() {
            let child = match node {
                Node::Child(child) => *child,
                Node::Text(text) if text.trim().is_empty() => continue,
                _ => {
                    return Err(Error::new(
                        ErrorKind::Internal,
                        format!(
                            "the HTML of the table at {} holds something else than its columns, elements with a \
                             `bails:id`",
                            markup.location()
                        ),
                    ));
                }
            };
            let column = self.column(child.id()).ok_or_else(|| {
                Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the table has no column `{}`, which its HTML has at {}",
                        child.id(),
                        child.location()
                    ),
                )
            })?;
            let element = child.element();
            cells.push(Cells {
                markup: child,
                column,
                template: template(child, cx)?,
                css_class: element.and_then(|element| element.attribute("class")),
                footer: element.and_then(|element| element.attribute("data-footer")),
            });
        }
        Ok(cells)
    }

    /// The options of the table's element, `id` its id, and the columns of `cells`, then the one of `extras`.
    fn options(
        &self,
        id: String,
        cells: &[Cells<'_, P::Row>],
        extras: Option<&Extras>,
        look: &Look,
        cx: &RenderContext<'_>,
    ) -> Result<DataTableConfig> {
        let mut columns = Vec::with_capacity(cells.len() + 1);
        if self.selection != Selection::None {
            let mut checkbox = HtmlWriter::new();
            checkbox.markup("<input type=\"checkbox\"");
            checkbox.attribute("class", &look.classes(&[Part::TABLE_SELECT]));
            checkbox.attribute("data-dt-action", SELECT_ACTION);
            checkbox.attribute("data-dt-action-unchecked", DESELECT_ACTION);
            checkbox.attribute("aria-label", &cx.text("antilia-table-select-row")?);
            checkbox.markup(">");
            columns.push(DataTableColumn {
                template: checkbox.into_string(),
                css_class: Some(SELECTION_CLASS.to_owned()),
                footer_template: None,
            });
        }
        columns.extend(cells.iter().map(|cells| DataTableColumn {
            template: cells.template.clone(),
            css_class: cells.css_class.map(str::to_owned),
            footer_template: cells.footer.map(str::to_owned),
        }));
        if let Some(Extras {
            column: (class, _, template),
            ..
        }) = extras
        {
            columns.push(DataTableColumn {
                template: template.clone(),
                css_class: Some((*class).to_owned()),
                footer_template: None,
            });
        }
        Ok(DataTableConfig {
            id,
            data_url: Some(without_state(&cx.resource_url(ROWS_RESOURCE))),
            columns,
            selection: self.selection,
            infinite: self.infinite,
        })
    }

    /// Writes the content of the table's element: its navigation and its headers, its empty body, which the browser
    /// fills, and its footer.
    fn content(
        &self,
        cells: &[Cells<'_, P::Row>],
        table: &bails::table::TableState<P::Filter>,
        extras: Option<&Extras>,
        look: &Look,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let selectable = self.selection != Selection::None;
        let extra = extras.map(|extras| &extras.column);
        let titles = [
            cx.text("antilia-table-first")?,
            cx.text("antilia-table-previous")?,
            cx.text("antilia-table-next")?,
            cx.text("antilia-table-last")?,
        ];
        let select_page = cx.text("antilia-table-select-page")?;
        let out = cx.out();
        out.markup("<thead>");
        if !self.infinite {
            out.markup("<tr class=\"navigation\"><td");
            out.attribute(
                "colspan",
                &(cells.len() + usize::from(selectable) + usize::from(extra.is_some())).to_string(),
            );
            out.markup("><div class=\"ant-data-table-navigation\"><div class=\"ant-data-table-paging\"><div");
            out.attribute("class", &look.classes(&[Part::TABLE_NAVIGATOR_LABEL]));
            out.markup(
                "><div data-bails-navigation=\"label\" role=\"status\"></div></div><div class=\"navigator\"><div",
            );
            let pages = look.classes(&[Part::TABLE_PAGES]);
            if !pages.is_empty() {
                out.attribute("class", &pages);
            }
            out.markup(">");
            let link = look.added_classes(&[Part::TABLE_PAGE_LINK]);
            let buttons = [
                (FIRST_PAGE_ACTION, "first", "&lt;&lt;"),
                (PREVIOUS_PAGE_ACTION, "prev", "&lt;"),
                (NEXT_PAGE_ACTION, "next", "&gt;"),
                (LAST_PAGE_ACTION, "last", "&gt;&gt;"),
            ];
            for ((action, class, text), title) in buttons.into_iter().zip(&titles) {
                // Disabled until the rows tell which page is shown.
                out.markup("<a");
                if link.is_empty() {
                    out.attribute("class", class);
                } else {
                    out.attribute("class", &format!("{class} {link}"));
                }
                out.attribute("data-dt-action", action);
                out.attribute("title", title);
                out.markup(" aria-disabled=\"true\">");
                out.markup(text);
                out.markup("</a>");
            }
            out.markup("</div></div></div></div></td></tr>");
        }
        out.markup("<tr class=\"ant-data-table-headers\">");
        match self.selection {
            Selection::None => {}
            Selection::One => out.markup("<th class=\"ant-data-table-selection\"></th>"),
            Selection::Many => {
                out.markup("<th class=\"ant-data-table-selection\"><input type=\"checkbox\"");
                out.attribute("class", &look.classes(&[Part::TABLE_SELECT_PAGE]));
                out.attribute("data-dt-action", SELECT_PAGE_ACTION);
                out.attribute("data-dt-action-unchecked", DESELECT_PAGE_ACTION);
                out.attribute("aria-label", &select_page);
                out.markup("></th>");
            }
        }
        let headers = Headers::new(self.sort_of(table).cloned());
        for cells in cells {
            cx.render_child(cells.markup.id(), cells.column, cells.markup, &headers)?;
        }
        let out = cx.out();
        if let Some((class, header, _)) = extra {
            out.markup("<th");
            out.attribute("class", class);
            out.markup("><div class=\"ant-data-table-header\"><span class=\"ant-data-table-sort-title\">");
            out.text(header);
            out.markup("</span></div></th>");
        }
        out.markup("</tr></thead><tbody>");
        if let Some(extras) = extras {
            out.markup("<tr");
            out.attribute("class", extras.waiting);
            out.markup(" hidden></tr>");
        }
        out.markup("</tbody>");
        if cells.iter().any(|cells| cells.footer.is_some()) {
            out.markup("<tfoot><tr");
            out.attribute("class", &look.classes(&[Part::TABLE_FOOTER]));
            out.markup(">");
            if selectable {
                out.markup("<td class=\"ant-data-table-selection\"></td>");
            }
            for cells in cells {
                out.markup("<td");
                if let Some(class) = cells.css_class {
                    out.attribute("class", class);
                }
                out.markup("></td>");
            }
            if let Some((class, _, _)) = extra {
                out.markup("<td");
                out.attribute("class", class);
                out.markup("></td>");
            }
            out.markup("</tr></tfoot>");
        }
        Ok(())
    }
}

/// The CSS class of the column of the checkboxes that select rows.
const SELECTION_CLASS: &str = "ant-data-table-selection";

/// A column of the table's HTML, of rows `R`.
struct Cells<'m, R> {
    /// Its markup, the element with its `bails:id`.
    markup: &'m Markup,
    /// Its component.
    column: &'m Column<R>,
    /// The template of its cells.
    template: String,
    /// Its CSS class.
    css_class: Option<&'static str>,
    /// The template of its cell in the footer row.
    footer: Option<&'static str>,
}

/// The template of the cells of the column `column`: its content in the table's HTML, with its `<bails:message>`s and
/// `bails:message-…` attributes (#242) written in the page's language.
pub(crate) fn template(column: &Markup, cx: &RenderContext<'_>) -> Result<String> {
    let mut out = HtmlWriter::new();
    for node in column.body() {
        match node {
            Node::Text(text) => out.markup(text),
            Node::Message(message) => out.text(&cx.text(message.key())?),
            Node::MessageAttribute(attribute) => out.attribute(attribute.name(), &cx.text(attribute.message().key())?),
            _ => {
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the column `{}` at {} holds components, which a template of the browser cannot",
                        column.id(),
                        column.location()
                    ),
                ));
            }
        }
    }
    Ok(out.into_string())
}

/// `url` without its parameter `s`, the token of the page's state.
fn without_state(url: &str) -> String {
    let Some((path, query)) = url.split_once('?') else {
        return url.to_owned();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| pair.split('=').next() != Some(STATE_PARAM))
        .collect();
    if kept.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{}", kept.join("&"))
    }
}

fn no_key(action: &str) -> Error {
    Error::new(ErrorKind::BadRequest, format!("the action `{action}` names no row"))
}

fn parse_key<P: DataProvider>(key: &str) -> Result<<P::Row as Keyed>::Key>
where
    <P::Row as Keyed>::Key: FromStr,
{
    key.parse()
        .map_err(|_| Error::new(ErrorKind::BadRequest, format!("`{key}` is no row's key")))
}

impl<S, P, C> Component<S> for AntiliaTable<S, P, C>
where
    S: Send + Sync,
    P: DataProvider,
    P::Row: Serialize,
    <P::Row as Keyed>::Key: FromStr,
    C: EachChild<Column<P::Row>> + Send + Sync,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        self.render_with(markup, state, None, cx)
    }

    /// The table renders itself again when its rows sort or load (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        if event.name() != ACTION_EVENT {
            let error = Error::new(
                ErrorKind::NotFound,
                format!("the table takes no `{}` events", event.name()),
            );
            return Box::pin(ready(Err(error)));
        }
        Box::pin(self.act(event, state, cx))
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        if name != ROWS_RESOURCE {
            let error = Error::new(ErrorKind::NotFound, format!("the table has no resource `{name}`"));
            return Box::pin(ready(Err(error)));
        }
        Box::pin(self.rows(params, state, cx))
    }

    /// Gives the widgets inside it its own look, if it has one (#301).
    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        self.look.provide(state, given);
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        crate::head::<DataTable>(head);
        Ok(())
    }
}

/// The actions left out of a row, and those disabled on it with their reasons: what
/// [`AntiliaTable::row_actions`] gives for each row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowActions {
    hidden: Vec<String>,
    /// The actions disabled, with the keys of their reasons among the table's texts (#11); an empty key for none.
    disabled: Vec<(String, String)>,
}

impl RowActions {
    /// All actions, none left out or disabled.
    pub fn new() -> Self {
        Self::default()
    }

    /// The same, with `action` left out of the row.
    pub fn hide(mut self, action: impl Into<String>) -> Self {
        self.hidden.push(action.into());
        self
    }

    /// The same, with `action` disabled on the row, for the reason that the table's text `reason` says (#11); an empty
    /// key gives no reason, and the action's element keeps its title.
    pub fn disable(mut self, action: impl Into<String>, reason: impl Into<String>) -> Self {
        self.disabled.push((action.into(), reason.into()));
        self
    }

    /// Whether `action` is neither left out of the row nor disabled on it.
    pub fn allows(&self, action: &str) -> bool {
        !self.hidden.iter().any(|hidden| hidden == action)
            && !self.disabled.iter().any(|(disabled, _)| disabled == action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_url_of_the_rows_leaves_the_state_to_the_browser() {
        assert_eq!(without_state("/orders?s=7f3a.4&r=orders.rows"), "/orders?r=orders.rows");
        assert_eq!(
            without_state("/orders?id=4&s=1&r=list:3:orders.rows"),
            "/orders?id=4&r=list:3:orders.rows"
        );
        assert_eq!(without_state("/orders?s=1"), "/orders");
        assert_eq!(without_state("?r=orders.rows"), "?r=orders.rows");
        assert_eq!(
            without_state("/orders?sort=name&r=x.rows"),
            "/orders?sort=name&r=x.rows"
        );
    }
}
