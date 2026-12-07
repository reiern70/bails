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
//! table's filter as a form's field does, such as a [`TextFilter`], through a lens into
//! [`TableState::filter`]; and, under one column, the buttons that apply the filter from the first page and clear it
//! ([`Filter::Buttons`]). Its fields are a form's (#9): the table sits in a [`Form`](crate::Form), whose submit takes
//! their input, checks it and writes it into the filter, as Wicket's `FilterForm` does. The Enter key in a field
//! submits the form with its first button, so a table whose filter buttons come first in the form applies its filter
//! with it.
//!
//! # Markup
//!
//! The table's element in the page's template is a `<table>`, and the table writes its content, its `<thead>`,
//! `<tbody>` and `<tfoot>`, from a template of its own, with the classes of Wicket's data table that the style sheets
//! of a widgets crate dress (`ant-data-table` on the `<table>`, the page's): `navigation`, `navigatorLabel`,
//! `navigator`, `goto` and `first`, `prev`, `next`, `last` for the navigator; `headers`, `wicket_orderUp`,
//! `wicket_orderDown` and `wicket_orderNone` for the headers, with `aria-sort`; `even` and `odd` for the rows;
//! `filters` and `norecords`.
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
//! use bails::{Component, DataPage, InState, Keyed, Label, Loaded, PageContext, Result, lens, template};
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
//!         Box::new(OrdersView {
//!             orders: DataTable::new(InState(lens!(Shown => orders)), |page: &View| &page.data().orders)
//!                 .column(PropertyColumn::new("number", |order: &Order| order.id).sortable("id"))
//!                 .column(PropertyColumn::new("customer", lens!(Order => customer)).sortable("customer"))
//!                 .column(LinkColumn::new("open", |page: &mut View, order: &Order, cx| {
//!                     page.opened = Some(order.id);
//!                     cx.add("opened");
//!                 })),
//!             opened: Label::new(|page: &View| page.opened.map(|id| id.to_string()).unwrap_or_default()),
//!         })
//!     }
//! }
//! ```

mod column;
mod state;

use std::collections::HashSet;

use crate::form::Button;
use crate::path::key_search;
use crate::{
    Args, Child, Children, Component, ComponentExt, ComponentPath, Constant, Container, Error, ErrorKind, EventContext,
    Keyed, Label, Lens, Link, Markup, RenderContext, Result, Template, TextsBuilder, template,
};

pub use column::{Column, Filter, LinkColumn, PanelColumn, PropertyColumn, TextFilter};
pub use state::{TableRows, TableState, last_page};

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

/// The part `id` of the cells: a cell's `<span>`, a link column's `<a>` or `<button>`, a header's link, a
/// text filter's field, the filter row's buttons.
fn part(id: &str) -> &'static Markup {
    <PartsView<(), (), (), (), (), ()> as Template>::markup()
        .find(id)
        .unwrap_or_else(|| panic!("the template of the table's parts has no `{id}`"))
}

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

/// How many links to pages the navigator shows around the page shown, as Wicket's `PagingNavigation`.
const PAGE_LINKS: u64 = 10;

/// What reads the rows a table shows from the tree's state.
type RowsFn<S, R> = dyn for<'s> Fn(&'s S) -> &'s TableRows<R> + Send + Sync;

/// A table of rows `R` of a [`DataProvider`](crate::data::DataProvider), rendered on the server, in a page whose tree's
/// state is `S`, with a filter `F`: see the [module](self).
pub struct DataTable<S, R, F = ()> {
    state: Box<dyn Lens<S, Target = TableState<F>>>,
    rows: Box<RowsFn<S, R>>,
    columns: Vec<Box<dyn Column<S, R>>>,
    top: Vec<Toolbar>,
    bottom: Vec<Toolbar>,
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
            top: vec![Toolbar::Navigation, Toolbar::Headers],
            bottom: vec![Toolbar::NoRecords],
        }
    }

    /// The same table, with `column` after the columns it has.
    pub fn column(mut self, column: impl Column<S, R> + 'static) -> Self {
        self.columns.push(Box::new(column));
        self
    }

    /// The same table, with `toolbars` at its top, in this order, in place of those it had; a toolbar given twice
    /// counts once.
    pub fn top_toolbars(mut self, toolbars: impl IntoIterator<Item = Toolbar>) -> Self {
        self.top = distinct(toolbars);
        self
    }

    /// The same table, with `toolbars` at its bottom, in this order, in place of those it had; a toolbar given twice
    /// counts once.
    pub fn bottom_toolbars(mut self, toolbars: impl IntoIterator<Item = Toolbar>) -> Self {
        self.bottom = distinct(toolbars);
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
        cx.add(table);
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

    /// How many columns the table has, for the cells that span them all, as a `colspan`.
    fn span(&self) -> String {
        self.columns.len().max(1).to_string()
    }
}

/// `toolbars`, each once.
fn distinct(toolbars: impl IntoIterator<Item = Toolbar>) -> Vec<Toolbar> {
    let mut distinct = Vec::new();
    for toolbar in toolbars {
        if !distinct.contains(&toolbar) {
            distinct.push(toolbar);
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
        cx.render_body(table_markup(), &self.parts(), state)?;
        cx.close_tag(markup);
        Ok(())
    }

    /// The table renders itself again when its pages turn, its rows sort or filter (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        let markup = table_markup().find(id)?;
        self.parts().take(id).map(|component| Child::owned(component, markup))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        visit_parts(table_markup(), &self.parts(), visit)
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
    parts: Vec<(&'static str, Box<dyn Component<S> + 'a>)>,
}

impl<'a, S> Parts<'a, S> {
    pub(crate) fn new() -> Self {
        Self { parts: Vec::new() }
    }

    /// The same parts, with `component` at `id`.
    pub(crate) fn with(mut self, id: &'static str, component: impl Component<S> + 'a) -> Self {
        self.parts.push((id, Box::new(component)));
        self
    }

    /// The component at `id`, taken out of the parts.
    pub(crate) fn take(self, id: &str) -> Option<Box<dyn Component<S> + 'a>> {
        self.parts
            .into_iter()
            .find(|(own, _)| *own == id)
            .map(|(_, component)| component)
    }
}

impl<S> Children<S> for Parts<'_, S> {
    fn get(&self, id: &str) -> Option<&dyn Component<S>> {
        self.parts
            .iter()
            .find(|(own, _)| *own == id)
            .map(|(_, component)| component.as_ref() as &dyn Component<S>)
    }
}

/// The table's `<thead>`, `top`, or its `<tfoot>`, `bottom`, with its toolbars; hidden without any.
struct Section<'a, S, R, F> {
    table: &'a DataTable<S, R, F>,
    toolbars: &'a [Toolbar],
}

impl<'a, S, R, F> Section<'a, S, R, F> {
    fn toolbar(&self, id: &str) -> Option<ToolbarPart<'a, S, R, F>> {
        self.toolbars
            .iter()
            .find(|toolbar| toolbar.id() == id)
            .map(|toolbar| ToolbarPart {
                table: self.table,
                kind: *toolbar,
            })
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
            let part = ToolbarPart {
                table: self.table,
                kind: *toolbar,
            };
            cx.render_child(toolbar.id(), &part, place, state)?;
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn is_visible(&self, _state: &S) -> bool {
        !self.toolbars.is_empty()
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        let place = markup.find("toolbars")?;
        self.toolbar(id).map(|part| Child::owned(Box::new(part), place))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let place = toolbars_markup(markup)?;
        for toolbar in self.toolbars {
            let part = ToolbarPart {
                table: self.table,
                kind: *toolbar,
            };
            visit(toolbar.id(), Child::borrowed(&part, place))?;
        }
        Ok(())
    }
}

/// A toolbar of the table, rendering its row.
struct ToolbarPart<'a, S, R, F> {
    table: &'a DataTable<S, R, F>,
    kind: Toolbar,
}

/// The texts of the navigator, known while it renders.
#[derive(Default)]
struct NavigationTexts {
    label: String,
    first: String,
    previous: String,
    next: String,
    last: String,
    /// The titles of the links to the pages, by the page's place among those shown.
    pages: Vec<String>,
}

/// The texts of the filter row's buttons, known while it renders.
#[derive(Default)]
struct ButtonTexts {
    filter: String,
    clear: String,
}

/// The pages whose links the navigator shows, around the page shown: from the first, counting from 0, to the one
/// before the end.
fn page_window(page: u64, pages: u64) -> (u64, u64) {
    let first = page
        .saturating_sub(PAGE_LINKS / 2)
        .min(pages.saturating_sub(PAGE_LINKS));
    (first, first.saturating_add(PAGE_LINKS).min(pages))
}

impl<'a, S, R, F> ToolbarPart<'a, S, R, F>
where
    S: Send + Sync + 'static,
    R: Keyed + Send + Sync,
    F: Default + Send + Sync + 'static,
{
    /// The navigator's parts, saying `texts`, for the page `state` shows.
    fn navigation(&self, state: &S, texts: NavigationTexts) -> Parts<'a, S> {
        let table = self.table;
        let rows = (table.rows)(state);
        let page = rows.page();
        let last = rows.pages().saturating_sub(1);
        let (first, end) = page_window(page, rows.pages());
        let to = |target: u64| {
            move |state: &mut S, cx: &mut EventContext<'_>| table.change(state, cx, 3, |table| table.set_page(target))
        };
        Parts::new()
            .with("label", Label::new(Constant(texts.label)))
            .with(
                "first",
                Link::new(to(0))
                    .enabled_when(Constant(page > 0))
                    .set_attribute("title", Constant(texts.first)),
            )
            .with(
                "previous",
                Link::new(to(page.saturating_sub(1)))
                    .enabled_when(Constant(page > 0))
                    .set_attribute("title", Constant(texts.previous)),
            )
            .with(
                "pages",
                PageLinks {
                    table,
                    first,
                    end,
                    page,
                    titles: texts.pages,
                },
            )
            .with(
                "next",
                Link::new(to(page.saturating_add(1).min(last)))
                    .enabled_when(Constant(page < last))
                    .set_attribute("title", Constant(texts.next)),
            )
            .with(
                "last",
                Link::new(to(last))
                    .enabled_when(Constant(page < last))
                    .set_attribute("title", Constant(texts.last)),
            )
    }

    /// The link of a sortable column's header, which sorts the rows by `key`, saying `title`.
    fn sort_link(&self, key: &'a str, title: String) -> impl Component<S> + 'a {
        let table = self.table;
        Link::new(move |state: &mut S, cx: &mut EventContext<'_>| {
            table.change(state, cx, 3, |table| table.sort_by(key))
        })
        .with_children(Parts::new().with("title", Label::new(Constant(title))))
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
            Toolbar::Navigation => {
                let markup = navigation_markup().find(id)?;
                self.navigation(state, NavigationTexts::default())
                    .take(id)
                    .map(|component| Child::owned(component, markup))
            }
            Toolbar::Headers => {
                let key = table.column_of(id)?.sort()?;
                Some(Child::owned(Box::new(self.sort_link(key, String::new())), part("sort")))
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
        let rows = (self.table.rows)(state);
        let label = if rows.rows().is_empty() {
            text(cx, "table-no-records", None)?
        } else {
            let shown = u64::try_from(rows.rows().len()).unwrap_or(u64::MAX);
            let args = Args::new()
                .with("from", rows.first().saturating_add(1))
                .with("to", rows.first().saturating_add(shown))
                .with("of", rows.count());
            text(cx, "table-rows", Some(&args))?
        };
        let (first, end) = page_window(rows.page(), rows.pages());
        let mut pages = Vec::new();
        for page in first..end {
            let args = Args::new().with("page", page.saturating_add(1));
            pages.push(text(cx, "table-page", Some(&args))?);
        }
        let texts = NavigationTexts {
            label,
            first: text(cx, "table-first", None)?,
            previous: text(cx, "table-previous", None)?,
            next: text(cx, "table-next", None)?,
            last: text(cx, "table-last", None)?,
            pages,
        };
        let parts = self.navigation(state, texts);
        let out = cx.out();
        out.markup("<td");
        out.attribute("colspan", &self.table.span());
        out.markup(">");
        cx.render_body(navigation_markup(), &parts, state)?;
        cx.out().markup("</td>");
        Ok(())
    }

    fn render_headers(&self, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let sort = self.table.table(state)?.sort().cloned();
        for column in &self.table.columns {
            let title = text(cx, column.header(), None)?;
            let order = column.sort().map(|key| match &sort {
                Some(sort) if sort.key == key => Some(sort.order),
                _ => None,
            });
            let mut classes: Vec<&str> = column.css_class().into_iter().collect();
            classes.extend(order.map(|order| match order {
                Some(crate::data::SortOrder::Ascending) => "wicket_orderUp",
                Some(crate::data::SortOrder::Descending) => "wicket_orderDown",
                None => "wicket_orderNone",
            }));
            let out = cx.out();
            out.markup("<th");
            if !classes.is_empty() {
                out.attribute("class", &classes.join(" "));
            }
            if let Some(order) = order {
                let aria = match order {
                    Some(crate::data::SortOrder::Ascending) => "ascending",
                    Some(crate::data::SortOrder::Descending) => "descending",
                    None => "none",
                };
                out.attribute("aria-sort", aria);
            }
            out.markup("><div class=\"ant-data-table-header\">");
            match column.sort() {
                Some(key) => {
                    let link = self.sort_link(key, title);
                    cx.render_child(column.id(), &link, part("sort"), state)?;
                }
                None => {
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
            Toolbar::Navigation => visit_parts(
                navigation_markup(),
                &self.navigation(state, NavigationTexts::default()),
                visit,
            ),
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

/// The links to the pages around the page shown, each in its `<span class="goto">`, at `pages:<page number>`; the
/// page shown's is disabled.
struct PageLinks<'a, S, R, F> {
    table: &'a DataTable<S, R, F>,
    /// The first page with a link, counting from 0.
    first: u64,
    /// The page after the last with a link.
    end: u64,
    /// The page shown.
    page: u64,
    /// The titles of the links, from the first; none outside rendering.
    titles: Vec<String>,
}

impl<'a, S, R, F> PageLinks<'a, S, R, F>
where
    S: Send + Sync + 'static,
    R: Keyed + Send + Sync,
    F: Default + Send + Sync + 'static,
{
    /// The `<span class="goto">` of `page`, counting from 0, and its link.
    fn item(&self, page: u64) -> impl Component<S> + 'a {
        let table = self.table;
        let title = usize::try_from(page - self.first)
            .ok()
            .and_then(|at| self.titles.get(at))
            .cloned()
            .unwrap_or_default();
        let link = Link::new(move |state: &mut S, cx: &mut EventContext<'_>| {
            table.change(state, cx, 5, |table| table.set_page(page));
        })
        .with_children(Parts::new().with("number", Label::new(Constant(page.saturating_add(1).to_string()))))
        .enabled_when(Constant(page != self.page))
        .set_attribute("title", Constant(title));
        Container::new(Parts::new().with("page", link))
    }

    /// The page whose link has the id `id`, its number, counting from 0.
    fn page_of(&self, id: &str) -> Option<u64> {
        let page = id.parse::<u64>().ok()?.checked_sub(1)?;
        (self.first..self.end).contains(&page).then_some(page)
    }
}

impl<S, R, F> Component<S> for PageLinks<'_, S, R, F>
where
    S: Send + Sync + 'static,
    R: Keyed + Send + Sync,
    F: Default + Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        for page in self.first..self.end {
            let id = page.saturating_add(1).to_string();
            cx.render_child(&id, &self.item(page), markup, state)?;
        }
        Ok(())
    }

    fn child<'b>(&'b self, markup: &'b Markup, _state: &S, id: &str) -> Option<Child<'b, S>> {
        let page = self.page_of(id)?;
        Some(Child::owned(Box::new(self.item(page)), markup))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for page in self.first..self.end {
            let id = page.saturating_add(1).to_string();
            visit(&id, Child::borrowed(&self.item(page), markup))?;
        }
        Ok(())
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
        cx.open_tag(markup);
        for (column, cell) in self.table.columns.iter().zip(&self.cells) {
            let out = cx.out();
            out.markup("<td");
            if let Some(class) = column.css_class() {
                out.attribute("class", class);
            }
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
    fn the_navigator_links_the_pages_around_the_one_shown() {
        assert_eq!(page_window(0, 3), (0, 3));
        assert_eq!(page_window(0, 100), (0, 10));
        assert_eq!(page_window(7, 100), (2, 12));
        assert_eq!(page_window(99, 100), (90, 100));
        assert_eq!(page_window(0, 0), (0, 0));
    }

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
