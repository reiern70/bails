//! The data table (#32): rows of a [`DataProvider`](crate::data::DataProvider) rendered on the server, a page at a
//! time, with headers that sort them, a navigator that turns the pages, a row that says when there are none, and a
//! filter row of form fields: Wicket's `DataTable`, `DefaultDataTable` and `AjaxFallbackDefaultDataTable` in one.
//!
//! # State and rows
//!
//! A [`DataTable`] keeps what it shows in the page's state, in a [`TableState`] it reaches through a lens: the page
//! shown, the sort and the filter. Its rows are never stored: the page's [`load`](crate::DataPage::load) reads the
//! page of them the state asks for, with [`TableRows::load`], and keeps them in its data, which the table reads with
//! a function of the tree's state, `|page: &View| &page.data().orders`. So only the page shown is read from the
//! database, once for each request, and the state stays small.
//!
//! # Columns
//!
//! The table's columns are given in code, each a [`Column`]: a [`PropertyColumn`] shows a value of the row, from a
//! lens or a closure; a [`LinkColumn`] holds a link, or a button, that runs a handler with its row; a
//! [`PanelColumn`] holds any component built from the row. A column has an id, the text of its header (by key,
//! #11), the key a click on its header sorts the rows by, a CSS class and a filter.
//!
//! # Paths
//!
//! Each row is at `<table>:rows:<its key>`, its [`Keyed`] key, which stays the same across pages and sorts, and each
//! cell at `<table>:rows:<key>:<column's id>`. An event finds its row among those the page loads for the state it
//! came with, by that key: never from the key alone, which comes from the browser. A row the page does not show, one
//! gone since or of another page, is not there, and the event is answered as one to a component that is not there.
//! The keys must show as path segments: numbers, or ASCII letters, digits, `_` and `-`.
//!
//! The toolbars are at `<table>:top:<toolbar>` and `<table>:bottom:<toolbar>` ([`Toolbar`]): a sortable column's
//! header link at `<table>:top:headers:<column's id>`; the navigator's links at `<table>:top:navigation:first`,
//! `previous`, `next`, `last` and `pages:<page number>:page`; a column's filter at
//! `<table>:top:filters:<column's id>`.
//!
//! # Ajax
//!
//! Ajax is not another table. The table's own links, its headers and its navigator, change its state and add the
//! table to the Ajax answer (#10): with the JavaScript client they update the table alone, and without it the
//! browser loads the page's new version, after a `POST`, as for every event (#6).
//!
//! # Filters
//!
//! A filter row ([`Toolbar::Filters`]) shows each column's filter under its header: a component that writes into the
//! table's filter as a form's field does, such as a [`TextFilter`], through a lens into [`TableState::filter`], or a
//! [`ChoiceFilter`], a drop-down that applies itself; and, under one column, the buttons that apply the filter from
//! the first page and clear it ([`Filter::Buttons`]). Its fields are a form's (#9): the table sits in a
//! [`Form`](crate::Form), whose submit takes their input, checks it and writes it into the filter, as Wicket's
//! `FilterForm` does. The Enter key in a field submits the form with its first button, so a table whose filter buttons
//! come first in the form applies its filter with it.
//!
//! # Rows in markup of the page's own
//!
//! A [`DataView`] or a [`GridView`] shows the rows in any markup, a [`PagingNavigator`] turns their pages, and a
//! [`SortLink`] sorts them, in the header cell a [`SortHeader`] is when they are a table's (#1388): each over a
//! [`TableState`], as the table, and each updates the component around it.
//!
//! # Markup
//!
//! The table's element in the page's template is a `<table>`, and the table writes its content, its `<thead>`,
//! `<tbody>` and `<tfoot>`, from a template of its own, with the classes of Wicket's data table that the style sheets
//! of a widgets crate dress (`ant-data-table` on the `<table>`, the page's): `navigation`, `navigatorLabel`,
//! `navigator`, `goto` and `first`, `prev`, `next`, `last` for the navigator; `headers`, `wicket_orderUp`,
//! `wicket_orderDown` and `wicket_orderNone` for the headers, with `aria-sort`; `even` and `odd` for the rows;
//! `filters` and `norecords`. Rows and cells get others with [`DataTable::row_attributes`] and
//! [`Column::cell_attributes`], and columns a `<colgroup>` with [`Column::col_attributes`].
//!
//! # Texts
//!
//! The table's texts are Fluent bundles in English, German, Spanish and French ([`text_languages`]), which the
//! application adds to its own with [`TableTextsExt::table_texts`], and words differently in its own bundles: the
//! keys start with `table-`. The headers' texts are the application's: the text with each column's id, or with the
//! key its [`header`](Column::header) gives.
//!
//! ```
//! use bails::data::{DataProvider, Query};
//! use bails::table::{DataTable, LinkColumn, PropertyColumn, TableRows, TableState};
//! use bails::{
//!     Component, ComponentExt, DataPage, Handle, InState, Keyed, Label, Loaded, PageContext, Result, lens, template,
//! };
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Clone)]
//! struct Order {
//!     id: u32,
//!     customer: String,
//! }
//!
//! impl Keyed for Order {
//!     type Key = u32;
//!
//!     fn key(&self) -> u32 {
//!         self.id
//!     }
//! }
//!
//! struct Orders;
//!
//! impl DataProvider for Orders {
//!     type Row = Order;
//!     type Filter = ();
//!     # async fn count(&self, _: &(), _: &PageContext<'_>) -> Result<u64> { Ok(0) }
//!     # async fn rows(&self, _: &Query<'_, ()>, _: &PageContext<'_>) -> Result<Vec<Order>> { Ok(vec![]) }
//!     # async fn row(&self, _: &u32, _: &PageContext<'_>) -> Result<Option<Order>> { Ok(None) }
//!     // count, rows and row read the database.
//! }
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Shown {
//!     orders: TableState,
//!     opened: Option<u32>,
//! }
//!
//! struct Data {
//!     orders: TableRows<Order>,
//! }
//!
//! type View = Loaded<Shown, Data>;
//!
//! // <table bails:id="orders" class="ant-data-table"></table> <p bails:id="opened"></p>
//! #[template("tests/templates/orders_table.html")]
//! struct OrdersView;
//!
//! struct OrdersPage;
//!
//! impl DataPage for OrdersPage {
//!     type Params = ();
//!     type State = Shown;
//!     type Data = Data;
//!
//!     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
//!         Ok(Shown::default())
//!     }
//!
//!     async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
//!         Ok(Data { orders: TableRows::load(&Orders, &shown.orders, 20, cx).await? })
//!     }
//!
//!     fn build(_page: &View) -> Box<dyn Component<View>> {
//!         let opened = Handle::new();
//!         Box::new(OrdersView {
//!             orders: DataTable::new(InState(lens!(Shown => orders)), |page: &View| &page.data().orders)
//!                 .column(PropertyColumn::new("number", |order: &Order| order.id).sortable("id"))
//!                 .column(PropertyColumn::new("customer", lens!(Order => customer)).sortable("customer"))
//!                 .column(LinkColumn::new("open", move |page: &mut View, order: &Order, cx| {
//!                     page.opened = Some(order.id);
//!                     cx.add(&opened);
//!                 })),
//!             opened: Label::new(|page: &View| page.opened.map(|id| id.to_string()).unwrap_or_default())
//!                 .handle(opened),
//!         })
//!     }
//! }
//! ```

mod column;
mod navigator;
mod sort;
mod state;
mod view;

use std::collections::HashSet;

use crate::form::Button;
use crate::hooks::{HookContext, KeptRow, Presence, RowHooks, RowPresence};
use crate::path::{find_each, key_search};
use crate::tag_attributes::Tag;
use crate::{
    Announcement, Args, Child, Children, Component, ComponentPath, Constant, Container, Error, ErrorKind, EventContext,
    Given, HtmlWriter, Keyed, Label, Lens, Link, Markup, RenderContext, Result, Template, TextsBuilder, template,
};

pub use crate::tag_attributes::TagAttributes;
pub use column::{ChoiceFilter, Column, Filter, LinkColumn, PanelColumn, PropertyColumn, TextFilter};
pub use navigator::{PageNavigation, PageRows, PagingNavigator};
pub use sort::{SortHeader, SortLink};
pub use state::{TableRows, TableState, last_page};
pub use view::{DataView, GridCells, GridView};

use column::{FilterApplied, FilterHeaders};
use navigator::Pager;
use sort::{aria_sort, order_class};

#[template("data_table.html")]
#[allow(dead_code)]
struct DataTableView;

#[template("navigation.html")]
#[allow(dead_code)]
struct NavigationView;

#[template("parts.html")]
#[allow(dead_code)]
struct PartsView;

/// The table's template: its `<thead>`, `<tbody>` and `<tfoot>`.
fn table_markup() -> &'static Markup {
    <DataTableView<(), (), ()> as Template>::markup()
}

/// The template of the navigator, in its row's cell.
fn navigation_markup() -> &'static Markup {
    <NavigationView<(), (), (), (), (), ()> as Template>::markup()
}

/// The part `id` of the table: a cell's `<span>`, a header's, the table's `<caption>`, a link column's `<a>` or
/// `<button>`, a header's link, a text filter's field, the filter row's buttons.
fn part(id: &str) -> &'static Markup {
    <PartsView<(), (), (), (), (), (), (), (), ()> as Template>::markup()
        .find(id)
        .unwrap_or_else(|| panic!("the template of the table's parts has no `{id}`"))
}

/// The id of the table's caption, and of its part.
const CAPTION: &str = "caption";

/// The texts of the table in each language they are written in.
const TEXTS: &[(&str, &str)] = &[
    ("en", include_str!("../../texts/table/en.ftl")),
    ("de", include_str!("../../texts/table/de.ftl")),
    ("es", include_str!("../../texts/table/es.ftl")),
    ("fr", include_str!("../../texts/table/fr.ftl")),
];

/// The languages the table's texts are written in: `en`, `de`, `es` and `fr`, those of the widgets of Advanced
/// Widgets.
pub fn text_languages() -> impl Iterator<Item = &'static str> {
    TEXTS.iter().map(|(language, _)| *language)
}

/// Adds the texts of the [`DataTable`] to an application's.
pub trait TableTextsExt {
    /// Adds the table's texts in each of `languages` that they are written in ([`text_languages`]), as `["en",
    /// "es"]`, to the application's texts in that language. The application writes them itself in its other
    /// languages, which [`Texts::check`](crate::Texts::check) finds lacking; and it words them its own way in its own
    /// bundles, added after these.
    fn table_texts(self, languages: &[&str]) -> Self;
}

impl TableTextsExt for TextsBuilder {
    fn table_texts(mut self, languages: &[&str]) -> Self {
        for (language, ftl) in TEXTS {
            if languages.contains(language) {
                self = self.add(language, *ftl);
            }
        }
        self
    }
}

/// The text `key` for the component being rendered, with `args`; the error of a missing text of the table's own says
/// where they come from.
fn text(cx: &RenderContext<'_>, key: &str, args: Option<&Args>) -> Result<String> {
    let found = match args {
        Some(args) => cx.text_with(key, args),
        None => cx.text(key),
    };
    found.map_err(|error| {
        if key.starts_with("table-") {
            Error::new(
                error.kind(),
                format!(
                    "{}; the application adds the data table's texts with `Texts::builder().table_texts(..)`",
                    error.message()
                ),
            )
        } else {
            error
        }
    })
}

/// The path `up` segments above `path`: from one of the table's own links to the table.
fn ancestor(path: &ComponentPath, up: usize) -> ComponentPath {
    let mut path = path.clone();
    for _ in 0..up {
        path.pop();
    }
    path
}

/// A toolbar of a [`DataTable`]: a row of its `<thead>`, at `<table>:top:<id>`, or of its `<tfoot>`, at
/// `<table>:bottom:<id>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Toolbar {
    /// The navigator, shown when the rows fill more than one page: the rows shown among how many, `table-rows`, and
    /// links to the first page, the one before, the pages around the one shown, the one after and the last, each with
    /// its title. Wicket's `NavigationToolbar`. Its id is `navigation`.
    Navigation,
    /// The columns' headers, with their texts; a sortable column's is a link that sorts the rows by it, up and then
    /// down, and tells how they are sorted, with `aria-sort`. Wicket's `HeadersToolbar`. Its id is `headers`.
    Headers,
    /// The columns' filters, under their headers: Wicket's `FilterToolbar`. Its id is `filters`.
    Filters,
    /// What the table shows when the filter keeps no rows, `table-no-records`. Wicket's `NoRecordsToolbar`. Its id
    /// is `no-records`.
    NoRecords,
}

impl Toolbar {
    /// The toolbar's id, the segment of its path.
    pub fn id(self) -> &'static str {
        match self {
            Self::Navigation => "navigation",
            Self::Headers => "headers",
            Self::Filters => "filters",
            Self::NoRecords => "no-records",
        }
    }
}

/// A toolbar of a table: one of its own, or a component of the application's (#1389).
enum Placed<S> {
    BuiltIn(Toolbar),
    /// The application's component, with its id among the toolbars of its section.
    Own(String, Box<dyn Component<S>>),
}

impl<S> Placed<S> {
    fn id(&self) -> &str {
        match self {
            Self::BuiltIn(toolbar) => toolbar.id(),
            Self::Own(id, _) => id,
        }
    }
}

/// Adds the application's `component` to `toolbars`, above `before` when it is there, else after them all.
fn add_toolbar<S>(toolbars: &mut Vec<Placed<S>>, before: Option<Toolbar>, component: Box<dyn Component<S>>) {
    let own = toolbars.iter().filter(|placed| matches!(placed, Placed::Own(..)));
    let id = format!("toolbar{}", own.count());
    let at = before.and_then(|before| toolbars.iter().position(|placed| placed.id() == before.id()));
    toolbars.insert(at.unwrap_or(toolbars.len()), Placed::Own(id, component));
}

/// The tags of a table that take [`TagAttributes`].
const TAG: Tag = Tag {
    what: "a row, a cell or a column of a DataTable",
    element: "td",
    written: &[],
};

/// The tag of a row that a component of another crate writes.
const ROW: Tag = Tag {
    what: "a row of a table",
    element: "tr",
    written: &["data-key", "data-number"],
};

impl TagAttributes {
    /// Writes the component's own classes, `class`, then these and the attributes into the start tag of a row's `<tr>`,
    /// for a table that writes its rows itself (#1839). It fails on the attributes [`attribute`](Self::attribute) may
    /// not give, and on the `data-key` and `data-number` of such a table.
    ///
    /// ```
    /// use bails::HtmlWriter;
    /// use bails::table::TagAttributes;
    ///
    /// let mut out = HtmlWriter::new();
    /// out.markup("<tr");
    /// TagAttributes::new().class("failed").write_row("even", &mut out)?;
    /// out.markup(">");
    /// assert_eq!(out.into_string(), "<tr class=\"even failed\">");
    /// # Ok::<(), bails::Error>(())
    /// ```
    pub fn write_row(&self, class: &str, out: &mut HtmlWriter) -> Result<()> {
        self.write(&ROW, Some(class), out)
    }
}

/// What gives the attributes of a row.
type RowAttributesFn<R> = dyn Fn(&R) -> TagAttributes + Send + Sync;

/// What reads the rows a table shows from the tree's state.
type RowsFn<S, R> = dyn for<'s> Fn(&'s S) -> &'s TableRows<R> + Send + Sync;

/// A table of rows `R` of a [`DataProvider`](crate::data::DataProvider), rendered on the server, in a page whose tree's
/// state is `S`, with a filter `F`: see the [module](self).
///
/// An Ajax event loads the page's data twice, before its handler and after it. A page whose
/// [`load_for_event`](crate::DataPage::load_for_event) asks [`TableRows::load_for_event`] reads the rows once for a sort
/// or another page.
pub struct DataTable<S, R, F = ()> {
    state: Box<dyn Lens<S, Target = TableState<F>>>,
    rows: Box<RowsFn<S, R>>,
    columns: Vec<Box<dyn Column<S, R>>>,
    top: Vec<Placed<S>>,
    bottom: Vec<Placed<S>>,
    caption: Option<Box<dyn Component<S>>>,
    row_attributes: Option<Box<RowAttributesFn<R>>>,
    navigation: PageNavigation<S>,
    row_hooks: RowHooks<S, R>,
}

impl<S, R, F> DataTable<S, R, F> {
    /// A table that keeps what it shows in the [`TableState`] `state` points at, and shows the rows `rows` reads from
    /// the tree's state: those the page's [`load`](crate::DataPage::load) read, `|page: &View| &page.data().orders`.
    /// It has no columns yet; its navigator and its headers are at its top, and what it shows when there are no rows
    /// at its bottom, as Wicket's `DefaultDataTable`.
    pub fn new<L, G>(state: L, rows: G) -> Self
    where
        L: Lens<S, Target = TableState<F>> + 'static,
        G: for<'s> Fn(&'s S) -> &'s TableRows<R> + Send + Sync + 'static,
    {
        Self {
            state: Box::new(state),
            rows: Box::new(rows),
            columns: Vec::new(),
            top: distinct([Toolbar::Navigation, Toolbar::Headers]),
            bottom: distinct([Toolbar::NoRecords]),
            caption: None,
            row_attributes: None,
            navigation: PageNavigation::new(),
            row_hooks: RowHooks::default(),
        }
    }

    /// The same table, whose rows hear their presence with `hooks` (#782), each at `<table>:rows:<its key>`: a row an
    /// event takes out of the page is removed, with what `hooks` keep of it, since the row may be gone from the data.
    pub fn row_hooks(mut self, hooks: RowHooks<S, R>) -> Self {
        self.row_hooks = hooks;
        self
    }

    /// The same table, with `column` after the columns it has.
    pub fn column(mut self, column: impl Column<S, R> + 'static) -> Self {
        self.columns.push(Box::new(column));
        self
    }

    /// The same table, with `toolbars` at its top, in this order, in place of those it had, the application's too; a
    /// toolbar given twice counts once.
    pub fn top_toolbars(mut self, toolbars: impl IntoIterator<Item = Toolbar>) -> Self {
        self.top = distinct(toolbars);
        self
    }

    /// The same table, with `toolbars` at its bottom, in this order, in place of those it had, the application's too; a
    /// toolbar given twice counts once.
    pub fn bottom_toolbars(mut self, toolbars: impl IntoIterator<Item = Toolbar>) -> Self {
        self.bottom = distinct(toolbars);
        self
    }

    /// The same table, with `toolbar`, a component of the application's, below the toolbars at its top (#1389).
    ///
    /// It renders into a `<tr>`, so its template holds the row's cells, `<td colspan="3">…</td>`. The first added is at
    /// `<table>:top:toolbar0`, the second at `<table>:top:toolbar1`, and so on.
    pub fn top_toolbar(mut self, toolbar: impl Component<S> + 'static) -> Self {
        add_toolbar(&mut self.top, None, Box::new(toolbar));
        self
    }

    /// The same table, with `toolbar` at its top as [`top_toolbar`](Self::top_toolbar) adds it, but above `before`, as a
    /// title above [`Toolbar::Headers`]; below them all when `before` is not there.
    pub fn top_toolbar_before(mut self, before: Toolbar, toolbar: impl Component<S> + 'static) -> Self {
        add_toolbar(&mut self.top, Some(before), Box::new(toolbar));
        self
    }

    /// The same table, with `toolbar`, a component of the application's, below the toolbars at its bottom, as a row of
    /// totals: as [`top_toolbar`](Self::top_toolbar), the first at `<table>:bottom:toolbar0`.
    pub fn bottom_toolbar(mut self, toolbar: impl Component<S> + 'static) -> Self {
        add_toolbar(&mut self.bottom, None, Box::new(toolbar));
        self
    }

    /// The same table, with `toolbar` at its bottom as [`bottom_toolbar`](Self::bottom_toolbar) adds it, but above
    /// `before`, as a row of totals above [`Toolbar::Navigation`]; below them all when `before` is not there.
    pub fn bottom_toolbar_before(mut self, before: Toolbar, toolbar: impl Component<S> + 'static) -> Self {
        add_toolbar(&mut self.bottom, Some(before), Box::new(toolbar));
        self
    }

    /// The same table, with `caption` in its `<caption>`, at `<table>:caption`, which screen readers announce as the
    /// table's name (#1389): a [`Label`] of a text, `Label::new(Constant(Text::new("orders")))`, or of a model of the
    /// state.
    pub fn caption(mut self, caption: impl Component<S> + 'static) -> Self {
        self.caption = Some(Box::new(caption));
        self
    }

    /// The same table, whose rows' `<tr>`s have the classes and attributes `attributes` gives for them, after their
    /// `even` or `odd` (#1389).
    pub fn row_attributes(mut self, attributes: impl Fn(&R) -> TagAttributes + Send + Sync + 'static) -> Self {
        self.row_attributes = Some(Box::new(attributes));
        self
    }

    /// The same table, whose [`Toolbar::Navigation`] shows what `navigation` says.
    pub fn navigation(mut self, navigation: PageNavigation<S>) -> Self {
        self.navigation = navigation;
        self
    }

    /// The table's state in `state`; an internal error when the lens points at nothing.
    fn table<'s>(&self, state: &'s S) -> Result<&'s TableState<F>> {
        self.state
            .get(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the lens of the table's state points at nothing"))
    }

    /// Changes the table's state in `state` with `change`, and adds the table, `up` segments above the component the
    /// event was sent to, to the Ajax answer.
    fn change(&self, state: &mut S, cx: &mut EventContext<'_>, up: usize, change: impl FnOnce(&mut TableState<F>)) {
        if let Some(table) = self.state.get_mut(state) {
            change(table);
        }
        let table = ancestor(cx.path(), up);
        cx.add_path(table);
    }

    /// Refuses columns whose ids are no path segments, or come twice.
    fn check_columns(&self, markup: &Markup) -> Result<()> {
        let mut seen = HashSet::with_capacity(self.columns.len());
        for column in &self.columns {
            let id = column.id();
            let problem = if !ComponentPath::is_valid_segment(id) {
                "is no path segment (ASCII letters, digits, `_` and `-`)"
            } else if !seen.insert(id) {
                "comes twice"
            } else {
                continue;
            };
            return Err(Error::new(
                ErrorKind::Internal,
                format!("the column `{id}` of the DataTable at {} {problem}", markup.location()),
            ));
        }
        Ok(())
    }

    /// The column whose id is `id`.
    fn column_of(&self, id: &str) -> Option<&dyn Column<S, R>> {
        self.columns
            .iter()
            .find(|column| column.id() == id)
            .map(|column| column.as_ref())
    }

    /// Writes the `<colgroup>`, with a `<col>` for each column, when a column gives its own attributes.
    fn write_columns(&self, out: &mut HtmlWriter) -> Result<()> {
        let columns: Vec<TagAttributes> = self.columns.iter().map(|column| column.col_attributes()).collect();
        if columns.iter().all(TagAttributes::is_empty) {
            return Ok(());
        }
        out.markup("<colgroup>");
        for (column, attributes) in self.columns.iter().zip(&columns) {
            if attributes.has("span") {
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the `<col>` of the column `{}` of a DataTable takes no `span`: it is of one column",
                        column.id()
                    ),
                ));
            }
            out.markup("<col");
            attributes.write(&TAG, None, out)?;
            out.markup(">");
        }
        out.markup("</colgroup>");
        Ok(())
    }

    /// How many columns the table has, for the cells that span them all, as a `colspan`.
    fn span(&self) -> String {
        self.columns.len().max(1).to_string()
    }

    /// Whether `quiet` holds for the components the table is given, and `column` for those of its cells: its own links
    /// and labels hear nothing and load nothing.
    fn all(&self, quiet: fn(&dyn Component<S>) -> bool, column: fn(&dyn Column<S, R>) -> bool) -> bool {
        let given = |placed: &Placed<S>| match placed {
            Placed::BuiltIn(_) => true,
            Placed::Own(_, component) => quiet(component.as_ref()),
        };
        self.caption.as_deref().is_none_or(quiet)
            && self.top.iter().chain(&self.bottom).all(given)
            && self.columns.iter().all(|own| {
                column(own.as_ref())
                    && own.header_component().is_none_or(quiet)
                    && match own.filter() {
                        Some(Filter::Field(field)) => quiet(field),
                        Some(Filter::Buttons) | None => true,
                    }
            })
    }

    /// The navigator of the toolbar at `<table>:<section>:navigation`.
    fn pager(&self) -> Pager<'_, S, R, F> {
        Pager {
            state: self.state.as_ref(),
            rows: self.rows.as_ref(),
            above: 2,
            navigation: &self.navigation,
        }
    }
}

/// `toolbars`, each once.
fn distinct<S>(toolbars: impl IntoIterator<Item = Toolbar>) -> Vec<Placed<S>> {
    let mut distinct: Vec<Placed<S>> = Vec::new();
    for toolbar in toolbars {
        if !distinct.iter().any(|placed| placed.id() == toolbar.id()) {
            distinct.push(Placed::BuiltIn(toolbar));
        }
    }
    distinct
}

impl<S, R, F> DataTable<S, R, F>
where
    S: Send + Sync + 'static,
    R: Keyed + Send + Sync,
    F: Default + Send + Sync + 'static,
{
    /// The parts of the table's template, which borrow the table.
    fn parts(&self) -> Parts<'_, S> {
        Parts::new()
            .with(
                "top",
                Section {
                    table: self,
                    toolbars: &self.top,
                },
            )
            .with("rows", Rows { table: self })
            .with(
                "bottom",
                Section {
                    table: self,
                    toolbars: &self.bottom,
                },
            )
    }
}

impl<S, R, F> Component<S> for DataTable<S, R, F>
where
    S: Send + Sync + 'static,
    R: Keyed + Send + Sync,
    F: Default + Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if !markup.has_body() {
            let name = markup.element().map_or("", |element| element.name());
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "a DataTable needs an element with a body, a <table>, but <{name}> at {} has none",
                    markup.location()
                ),
            ));
        }
        self.check_columns(markup)?;
        self.table(state)?;
        cx.open_tag(markup);
        if let Some(caption) = &self.caption {
            cx.render_child(CAPTION, caption.as_ref(), part(CAPTION), state)?;
        }
        self.write_columns(cx.out())?;
        cx.render_body(table_markup(), &self.parts(), state)?;
        cx.close_tag(markup);
        Ok(())
    }

    /// The table renders itself again when its pages turn, its rows sort or filter (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    fn hears_presence(&self) -> bool {
        !self.row_hooks.is_empty()
    }

    fn is_deaf(&self) -> bool {
        self.row_hooks.is_empty() && self.all(|component| component.is_deaf(), |column| column.is_deaf())
    }

    fn is_loadless(&self) -> bool {
        self.all(|component| component.is_loadless(), |column| column.is_loadless())
    }

    fn is_handleless(&self) -> bool {
        self.all(|component| component.is_handleless(), |column| column.is_handleless())
    }

    fn row_presence(&self) -> Option<&dyn RowPresence<S>> {
        (!self.row_hooks.is_empty()).then_some(self as &dyn RowPresence<S>)
    }

    /// A filter that applies itself says so once its form took the filters (#1390).
    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        announcement.hear(|FilterApplied, state, cx| {
            self.change(state, cx, 0, |table| table.set_page(0));
            Ok(())
        });
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        if id == CAPTION {
            let caption = self.caption.as_deref()?;
            return Some(Child::borrowed(caption, part(CAPTION)));
        }
        let markup = table_markup().find(id)?;
        self.parts().take(id, markup)
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        if let Some(caption) = self.caption.as_deref() {
            visit(CAPTION, Child::borrowed(caption, part(CAPTION)))?;
        }
        visit_parts(table_markup(), &self.parts(), visit)
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        let parts = table_markup().children().map(Markup::id);
        Some(parts.chain([CAPTION]).collect())
    }
}

impl<S, R: Keyed, F> RowPresence<S> for DataTable<S, R, F> {
    fn each_row(&self, state: &S, row: &mut crate::hooks::EachRow<'_>) -> Result<()> {
        self.row_hooks.each_row((self.rows)(state).rows(), row)
    }

    fn presence(&self, state: &S, row: &KeptRow, presence: Presence, cx: &mut HookContext<'_>) {
        self.row_hooks.presence(state, row, presence, cx);
    }
}

/// Visits the parts of `parts` in the order of `markup`.
fn visit_parts<S>(
    markup: &'static Markup,
    parts: &Parts<'_, S>,
    visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
) -> Result<()> {
    for child in markup.children() {
        if let Some(component) = parts.get(child.id()) {
            visit(child.id(), Child::borrowed(component, child))?;
        }
    }
    Ok(())
}

/// Components by id, built for one call: the children of the table's parts, which borrow the table.
pub(crate) struct Parts<'a, S> {
    parts: Vec<(&'static str, Part<'a, S>)>,
}

enum Part<'a, S> {
    Owned(Box<dyn Component<S> + 'a>),
    Borrowed(&'a dyn Component<S>),
}

impl<'a, S> Parts<'a, S> {
    pub(crate) fn new() -> Self {
        Self { parts: Vec::new() }
    }

    /// The same parts, with `component` at `id`.
    pub(crate) fn with(mut self, id: &'static str, component: impl Component<S> + 'a) -> Self {
        self.parts.push((id, Part::Owned(Box::new(component))));
        self
    }

    /// The same parts, with `component`, which another holds, at `id`.
    fn with_borrowed(mut self, id: &'static str, component: &'a dyn Component<S>) -> Self {
        self.parts.push((id, Part::Borrowed(component)));
        self
    }

    /// The component at `id`, taken out of the parts, in `markup`.
    pub(crate) fn take(self, id: &str, markup: &'a Markup) -> Option<Child<'a, S>> {
        let (_, part) = self.parts.into_iter().find(|(own, _)| *own == id)?;
        Some(match part {
            Part::Owned(component) => Child::owned(component, markup),
            Part::Borrowed(component) => Child::borrowed(component, markup),
        })
    }
}

impl<S> Children<S> for Parts<'_, S> {
    fn get(&self, id: &str) -> Option<&dyn Component<S>> {
        self.parts
            .iter()
            .find(|(own, _)| *own == id)
            .map(|(_, part)| match part {
                Part::Owned(component) => component.as_ref() as &dyn Component<S>,
                Part::Borrowed(component) => *component,
            })
    }
}

/// The table's `<thead>`, `top`, or its `<tfoot>`, `bottom`, with its toolbars; hidden without any.
struct Section<'a, S, R, F> {
    table: &'a DataTable<S, R, F>,
    toolbars: &'a [Placed<S>],
}

impl<'a, S, R, F> Section<'a, S, R, F>
where
    S: Send + Sync + 'static,
    R: Keyed + Send + Sync,
    F: Default + Send + Sync + 'static,
{
    fn toolbar<'m>(&self, toolbar: &'a Placed<S>, place: &'m Markup) -> Child<'m, S>
    where
        'a: 'm,
    {
        match toolbar {
            Placed::BuiltIn(kind) => Child::owned(
                Box::new(ToolbarPart {
                    table: self.table,
                    kind: *kind,
                }),
                place,
            ),
            Placed::Own(_, component) => Child::borrowed(component.as_ref(), place),
        }
    }
}

/// Where the toolbars of a section render.
fn toolbars_markup(section: &Markup) -> Result<&'static Markup> {
    section.find("toolbars").ok_or_else(|| {
        Error::new(
            ErrorKind::Internal,
            format!("the table's section at {} has no toolbars", section.location()),
        )
    })
}

impl<S, R, F> Component<S> for Section<'_, S, R, F>
where
    S: Send + Sync + 'static,
    R: Keyed + Send + Sync,
    F: Default + Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let place = toolbars_markup(markup)?;
        cx.open_tag(markup);
        for toolbar in self.toolbars {
            cx.render_child(toolbar.id(), self.toolbar(toolbar, place).component(), place, state)?;
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn is_visible(&self, _state: &S) -> bool {
        !self.toolbars.is_empty()
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        let place = markup.find("toolbars")?;
        let toolbar = self.toolbars.iter().find(|toolbar| toolbar.id() == id)?;
        Some(self.toolbar(toolbar, place))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let place = toolbars_markup(markup)?;
        for toolbar in self.toolbars {
            visit(toolbar.id(), self.toolbar(toolbar, place))?;
        }
        Ok(())
    }
}

/// A toolbar of the table, rendering its row.
struct ToolbarPart<'a, S, R, F> {
    table: &'a DataTable<S, R, F>,
    kind: Toolbar,
}

/// The texts of the filter row's buttons, known while it renders.
#[derive(Default)]
struct ButtonTexts {
    filter: String,
    clear: String,
}

impl<'a, S, R, F> ToolbarPart<'a, S, R, F>
where
    S: Send + Sync + 'static,
    R: Keyed + Send + Sync,
    F: Default + Send + Sync + 'static,
{
    /// The link of a sortable column's header, which sorts the rows by `key`, showing `component`, or else saying
    /// `title`.
    fn sort_link(
        &self,
        key: &'a str,
        component: Option<&'a dyn Component<S>>,
        title: String,
    ) -> impl Component<S> + 'a {
        let table = self.table;
        let shown = match component {
            Some(component) => Parts::new().with_borrowed("title", component),
            None => Parts::new().with("title", Label::new(Constant(title))),
        };
        Link::new(move |state: &mut S, cx: &mut EventContext<'_>| {
            table.change(state, cx, 3, |table| table.sort_by(key))
        })
        .with_children(shown)
    }

    /// The filter row's buttons, saying `texts`: one applies the filter the fields hold, from the first page, and the
    /// other clears it.
    fn buttons(&self, texts: ButtonTexts) -> impl Component<S> + 'a {
        let table = self.table;
        let filter = Button::new(move |state: &mut S, cx: &mut EventContext<'_>| {
            table.change(state, cx, 4, |table| table.set_page(0));
        })
        .with_children(Parts::new().with("text", Label::new(Constant(texts.filter))));
        let clear = Button::new(move |state: &mut S, cx: &mut EventContext<'_>| {
            table.change(state, cx, 4, |table| table.set_filter(F::default()));
        })
        .skip_validation()
        .with_children(Parts::new().with("text", Label::new(Constant(texts.clear))));
        Container::new(Parts::new().with("go", filter).with("clear", clear))
    }

    /// The child `id` of the toolbar, for `state`.
    fn part(&self, state: &S, id: &str) -> Option<Child<'a, S>> {
        let table = self.table;
        match self.kind {
            Toolbar::Navigation => table.pager().child(state, id),
            Toolbar::Headers => {
                let column = table.column_of(id)?;
                let component = column.header_component();
                match column.sort() {
                    Some(key) => Some(Child::owned(
                        Box::new(self.sort_link(key, component, String::new())),
                        part("sort"),
                    )),
                    None => Some(Child::borrowed(component?, part("header"))),
                }
            }
            Toolbar::Filters => match table.column_of(id)?.filter()? {
                Filter::Field(field) => Some(Child::borrowed(field, part("cell"))),
                Filter::Buttons => Some(Child::owned(
                    Box::new(self.buttons(ButtonTexts::default())),
                    part("buttons"),
                )),
            },
            Toolbar::NoRecords => None,
        }
    }

    fn render_navigation(&self, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let out = cx.out();
        out.markup("<td");
        out.attribute("colspan", &self.table.span());
        out.markup(">");
        self.table.pager().render(state, cx)?;
        cx.out().markup("</td>");
        Ok(())
    }

    fn render_headers(&self, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let sort = self.table.table(state)?.sort().cloned();
        for column in &self.table.columns {
            let component = column.header_component();
            let title = match component {
                Some(_) => String::new(),
                None => text(cx, column.header(), None)?,
            };
            let order = column.sort().map(|key| match &sort {
                Some(sort) if sort.key == key => Some(sort.order),
                _ => None,
            });
            let mut classes: Vec<&str> = column.css_class().into_iter().collect();
            classes.extend(order.map(order_class));
            let out = cx.out();
            out.markup("<th");
            if !classes.is_empty() {
                out.attribute("class", &classes.join(" "));
            }
            if let Some(order) = order {
                out.attribute("aria-sort", aria_sort(order));
            }
            out.markup("><div class=\"ant-data-table-header\">");
            match (column.sort(), component) {
                (Some(key), _) => {
                    let link = self.sort_link(key, component, title);
                    cx.render_child(column.id(), &link, part("sort"), state)?;
                }
                (None, Some(component)) => cx.render_child(column.id(), component, part("header"), state)?,
                (None, None) => {
                    out.markup("<span class=\"ant-data-table-sort-title\">");
                    out.text(&title);
                    out.markup("</span>");
                }
            }
            cx.out().markup("</div></th>");
        }
        Ok(())
    }

    fn render_filters(&self, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let mut texts = None;
        for column in &self.table.columns {
            let out = cx.out();
            out.markup("<td");
            if let Some(class) = column.css_class() {
                out.attribute("class", class);
            }
            out.markup(">");
            match column.filter() {
                Some(Filter::Field(field)) => cx.render_child(column.id(), field, part("cell"), state)?,
                Some(Filter::Buttons) => {
                    let texts = match texts.take() {
                        Some(texts) => texts,
                        None => ButtonTexts {
                            filter: text(cx, "table-filter", None)?,
                            clear: text(cx, "table-clear", None)?,
                        },
                    };
                    cx.render_child(column.id(), &self.buttons(texts), part("buttons"), state)?;
                }
                None => {}
            }
            cx.out().markup("</td>");
        }
        Ok(())
    }

    fn render_no_records(&self, cx: &mut RenderContext<'_>) -> Result<()> {
        let none = text(cx, "table-no-records", None)?;
        let out = cx.out();
        out.markup("<td");
        out.attribute("colspan", &self.table.span());
        out.markup(">");
        out.text(&none);
        out.markup("</td>");
        Ok(())
    }
}

impl<S, R, F> Component<S> for ToolbarPart<'_, S, R, F>
where
    S: Send + Sync + 'static,
    R: Keyed + Send + Sync,
    F: Default + Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let class = match self.kind {
            Toolbar::Navigation => "navigation",
            Toolbar::Headers => "headers",
            Toolbar::Filters => "filters",
            Toolbar::NoRecords => "norecords",
        };
        cx.append_attribute("class", class, " ");
        cx.open_tag(markup);
        match self.kind {
            Toolbar::Navigation => self.render_navigation(state, cx)?,
            Toolbar::Headers => self.render_headers(state, cx)?,
            Toolbar::Filters => self.render_filters(state, cx)?,
            Toolbar::NoRecords => self.render_no_records(cx)?,
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn is_visible(&self, state: &S) -> bool {
        let rows = (self.table.rows)(state);
        match self.kind {
            Toolbar::Navigation => rows.pages() > 1,
            Toolbar::NoRecords => rows.count() == 0,
            Toolbar::Headers | Toolbar::Filters => true,
        }
    }

    fn provide(&self, _state: &S, given: &mut Given<'_>) {
        if self.kind == Toolbar::Filters {
            let columns = self.table.columns.iter().filter(|column| column.filter().is_some());
            let headers = columns.map(|column| (column.id().to_owned(), column.header().to_owned()));
            given.give(FilterHeaders(headers.collect()));
        }
    }

    fn child<'b>(&'b self, _markup: &'b Markup, state: &S, id: &str) -> Option<Child<'b, S>> {
        self.part(state, id)
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        match self.kind {
            Toolbar::Navigation => self.table.pager().for_each_child(state, visit),
            Toolbar::Headers | Toolbar::Filters => {
                for column in &self.table.columns {
                    if let Some(child) = self.part(state, column.id()) {
                        visit(column.id(), child)?;
                    }
                }
                Ok(())
            }
            Toolbar::NoRecords => Ok(()),
        }
    }
}

/// The table's rows, each at the key of its row, in the `<tr>` of the table's template.
struct Rows<'a, S, R, F> {
    table: &'a DataTable<S, R, F>,
}

impl<'a, S, R: Keyed, F> Rows<'a, S, R, F> {
    /// The row `row`, the `index`th of the page.
    fn row(&self, row: &R, index: usize) -> Row<'a, S, R, F> {
        Row {
            table: self.table,
            cells: self.table.columns.iter().map(|column| column.cell(row)).collect(),
            even: index.is_multiple_of(2),
            attributes: self.table.row_attributes.as_ref().map(|of| of(row)).unwrap_or_default(),
            cell_attributes: self
                .table
                .columns
                .iter()
                .map(|column| column.cell_attributes(row))
                .collect(),
        }
    }
}

impl<S, R, F> Component<S> for Rows<'_, S, R, F>
where
    S: Send + Sync + 'static,
    R: Keyed + Send + Sync,
    F: Default + Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let rows = (self.table.rows)(state);
        let mut seen = HashSet::with_capacity(rows.rows().len());
        for (index, row) in rows.rows().iter().enumerate() {
            let key = row.key().to_string();
            let problem = if !ComponentPath::is_valid_segment(&key) {
                "is no path segment (ASCII letters, digits, `_` and `-`)"
            } else if !seen.insert(key.clone()) {
                "comes twice on the page"
            } else {
                cx.render_child(&key, &self.row(row, index), markup, state)?;
                continue;
            };
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the key `{key}` of a row of the DataTable at {} {problem}",
                    markup.location()
                ),
            ));
        }
        Ok(())
    }

    fn child<'b>(&'b self, markup: &'b Markup, state: &S, id: &str) -> Option<Child<'b, S>> {
        let rows = (self.table.rows)(state).rows();
        let finds = key_search::<R::Key>(id);
        let index = rows.iter().position(|row| finds(&row.key()))?;
        Some(Child::owned(Box::new(self.row(&rows[index], index)), markup))
    }

    fn find_children<'b>(&'b self, markup: &'b Markup, state: &S, ids: &[&str]) -> Vec<Option<Child<'b, S>>> {
        if let [id] = ids {
            return vec![self.child(markup, state, id)];
        }
        let rows = (self.table.rows)(state).rows().iter().enumerate();
        find_each(ids, rows, |(_, row)| row.key().to_string())
            .into_iter()
            .map(|found| {
                let (index, row) = found?;
                Some(Child::owned(Box::new(self.row(row, index)), markup))
            })
            .collect()
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for (index, row) in (self.table.rows)(state).rows().iter().enumerate() {
            let key = row.key().to_string();
            visit(&key, Child::borrowed(&self.row(row, index), markup))?;
        }
        Ok(())
    }
}

/// A row of the table, its `<tr>`, with the components of its cells.
struct Row<'a, S, R, F> {
    table: &'a DataTable<S, R, F>,
    cells: Vec<Box<dyn Component<S> + 'a>>,
    /// Whether the row is the first, third, … of the page: Wicket's `OddEvenItem`, counting from 0.
    even: bool,
    attributes: TagAttributes,
    /// Those of each cell's `<td>`.
    cell_attributes: Vec<TagAttributes>,
}

impl<S, R, F> Component<S> for Row<'_, S, R, F>
where
    S: Send + Sync + 'static,
    R: Keyed + Send + Sync,
    F: Default + Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let place = part("cell");
        cx.append_attribute("class", if self.even { "even" } else { "odd" }, " ");
        self.attributes.apply(&TAG, cx)?;
        cx.open_tag(markup);
        let cells = self.cells.iter().zip(&self.cell_attributes);
        for (column, (cell, attributes)) in self.table.columns.iter().zip(cells) {
            let out = cx.out();
            out.markup("<td");
            attributes.write(&TAG, column.css_class(), out)?;
            out.markup(">");
            cx.render_child(column.id(), cell.as_ref(), place, state)?;
            cx.out().markup("</td>");
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn child<'b>(&'b self, _markup: &'b Markup, _state: &S, id: &str) -> Option<Child<'b, S>> {
        let at = self.table.columns.iter().position(|column| column.id() == id)?;
        Some(Child::borrowed(self.cells[at].as_ref(), part("cell")))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let place = part("cell");
        for (column, cell) in self.table.columns.iter().zip(&self.cells) {
            visit(column.id(), Child::borrowed(cell.as_ref(), place))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_paths_of_the_tables_links_lead_up_to_the_table() {
        let link = ComponentPath::parse("form:people:top:navigation:next").unwrap();
        assert_eq!(ancestor(&link, 3).as_str(), "form:people");
    }

    #[test]
    fn every_language_has_the_same_texts() {
        let keys = |ftl: &str| -> Vec<String> {
            ftl.lines()
                .filter(|line| !line.starts_with('#') && line.contains(" = "))
                .map(|line| line.split(" = ").next().unwrap_or_default().to_owned())
                .collect()
        };
        let english = keys(TEXTS[0].1);
        assert!(english.iter().all(|key| key.starts_with("table-")), "{english:?}");
        for (language, ftl) in TEXTS {
            assert_eq!(keys(ftl), english, "the texts in `{language}`");
        }
    }
}
