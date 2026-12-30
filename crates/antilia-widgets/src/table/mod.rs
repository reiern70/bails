//! The data table of Advanced Widgets (#62), rendered on the server (#229), in the markup and with the classes Advanced
//! Widgets draws its table with, in each of its looks.
//!
//! An [`AntiliaTable`] keeps what it shows in the page's state, in a [`TableState`] it reaches through a lens: the
//! page shown, the sort, the filter and the selected rows. Its rows are never stored: the page's
//! [`load`](bails::DataPage::load) reads those the state shows with a [`Reading`] into a [`TableData`], which the table
//! reads with a function of the tree's state. A page switches between it and Bails' own
//! [`DataTable`](bails::table::DataTable) without changing its state (#135, [`AsTableState`]).
//!
//! # Columns
//!
//! The table's columns are written in its HTML, each an element with a `bails:id` of its own whose content is the
//! template of its cells: `{{name}}` is the row's field `name`, escaped, `{{{html}}}` the field as it is (see
//! [`Column`]), `{{@number}}` the row's number, `{{@key}}` its key, and an element with `data-dt-action="<action>"`
//! sends a row's action. A check box with `data-dt-checked="<field>"` is checked when that field is `true`, and sends
//! its action, or, unchecked, the action with the suffix `_unchecked` ([`AntiliaTable::check_action`]). The element's `data-footer` is the template of the column's cell in the footer row.
//!
//! ```html
//! <table bails:id="people">
//!   <td bails:id="name" class="name">{{name}}</td>
//!   <td bails:id="email">{{email}}</td>
//!   <td bails:id="greet"><a role="button" data-dt-action="greet"><bails:message key="greet"/></a></td>
//! </table>
//! ```
//!
//! # Actions
//!
//! A row's action sends the table's event `action`, with the fields `action` and `key`, or, as a link without
//! JavaScript, the event [`link_event`] names, with a key of that link alone (#131). The table finds the row among those
//! the page loaded, never from the key alone. A row it does not show, an action no handler takes, or one that
//! [`RowActions`] leave out or disable runs nothing: the table renders itself again and tells
//! [`on_not_found_action`](AntiliaTable::on_not_found_action). The actions whose names start with `_` are the table's own: selection, navigation, «Show more» and
//! sorting, by the key of one of its columns alone (#151).

pub(crate) mod column;
pub(crate) mod columns;
mod confirm;
mod export;
mod json;
mod mounted;
mod navigation;
mod push;
mod state;
pub(crate) mod template;

use std::borrow::Cow;
use std::collections::HashSet;
use std::future::{Future, ready};
use std::marker::PhantomData;
use std::str::FromStr;
use std::sync::Arc;

use bails::ajax::EVENT_ATTRIBUTE_PREFIX;
use bails::data::{DataProvider, Query, Sort};
use bails::handle::Address;
use bails::hooks::{HookContext, KeptRow, Presence, RowHooks, RowPresence};
use bails::markup::Node;
use bails::path::find_each;
use bails::push::{PUSH_ATTRIBUTE, PUSH_EVENT, Topic, TopicOf};
use bails::table::{TagAttributes, last_page};
use bails::{
    Announcement, Answer, Args, BoxFuture, Child, Component, ComponentPath, Download, EachChild, Error, ErrorKind,
    Event, EventContext, Head, HtmlWriter, Keyed, Lens, Markup, Mode, Model, NamedRef, PageContext, Params, Reach,
    RenderContext, ResourceContext, Result, TrustedHtml, WithChildren,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::ProgressOptions;
use crate::crud::SearchLook;
use crate::icon::Icon;
use crate::look::{Look, Part, WidgetLook};
use crate::progress_bar::{bar_classes, write_bar};
use crate::shared::{unknown_name, warn_unknown};
use crate::{assets, crud, modules};

pub use column::{Column, Fields, Headers};
pub use columns::{
    ColumnStore, ColumnsState, EXTRAS_COLUMN, FileColumnStore, KeptColumns, MIN_WIDTH, MOST_WIDTH, Resizing,
    SELECTION_COLUMN, SessionColumnStore,
};
pub use export::{Export, ExportFormat, ExportValue};
pub(crate) use json::poll_millis;
pub use json::{ANSWER_MOST, JsonRows, MOST_ROWS_ASKED, RECOUNT_ACTION, ROWS_CALL};
pub use mounted::{JsonRowsResource, MountedRows, RowsQuery};
pub use navigation::{BIN, BodyHeight, DOWNLOAD, PENCIL, PLUS, Place, ToolbarAction};
pub use push::{MOST_PUSHED_KEYS, RowsPush};
pub use state::{AsTableState, TableState};

use column::Tools;
use columns::Facts;
use export::{Exporting, Sheet};
use navigation::{COLUMNS, MAX_PAGE_LINKS, Navigating, TableHandler, ToolbarHandler, pages_around};
use template::{RowActionsOf, Template, fill};

pub use confirm::{CANCEL_ACTION, CONFIRM_ACTION, Confirmation};

/// The table's event that a row's action sends, with the fields [`ACTION_FIELD`] and [`KEY_FIELD`]; and the start of
/// the names of the events of its links without JavaScript, `action-<action>-<key>` ([`link_event`]).
pub const ACTION_EVENT: &str = "action";

/// The field of the [`ACTION_EVENT`] that names the action.
pub const ACTION_FIELD: &str = "action";

/// The field of the [`ACTION_EVENT`] that holds the key of the action's row.
pub const KEY_FIELD: &str = "key";

/// The action that selects a row.
pub const SELECT_ACTION: &str = "_antilia-select";

/// The action that leaves a row unselected.
pub const DESELECT_ACTION: &str = "_antilia-deselect";

/// The action that selects the rows shown.
pub const SELECT_PAGE_ACTION: &str = "_antilia-select-page";

/// The action that leaves the rows shown unselected.
pub const DESELECT_PAGE_ACTION: &str = "_antilia-deselect-page";

/// The action that shows the first page.
pub const FIRST_PAGE_ACTION: &str = "_bails-first";

/// The action that shows the page before the one shown.
pub const PREVIOUS_PAGE_ACTION: &str = "_bails-previous";

/// The action that shows the page after the one shown.
pub const NEXT_PAGE_ACTION: &str = "_bails-next";

/// The action that shows the last page.
pub const LAST_PAGE_ACTION: &str = "_bails-last";

/// The start of the action that shows a page, counting from 0: `_antilia-page:<page>`.
pub const PAGE_ACTION_PREFIX: &str = "_antilia-page:";

/// The action of the choice of the rows a page shows, whose field [`VALUE_FIELD`] holds how many.
pub const ROWS_PER_PAGE_ACTION: &str = "_antilia-rows-per-page";

/// The action that selects every row the filter keeps.
pub const SELECT_ALL_ACTION: &str = "_antilia-select-all";

/// The action that leaves every row unselected.
pub const CLEAR_SELECTION_ACTION: &str = "_antilia-clear-selection";

/// The field of the [`ACTION_EVENT`] that holds the value of a choice.
pub const VALUE_FIELD: &str = "value";

/// The action of an infinite table that shows its next page below its rows.
pub const MORE_ACTION: &str = "_antilia-more";

/// The start of the action that sorts the rows by a column's key: `_bails-sort:<key>`.
pub const SORT_ACTION_PREFIX: &str = "_bails-sort:";

/// The action of the column chooser, whose field [`VALUE_FIELD`] holds the ids of the columns chosen, separated by
/// commas (#410).
pub const SHOW_COLUMNS_ACTION: &str = "_antilia-show-columns";

/// The action that moves a column, whose field [`VALUE_FIELD`] holds `<from>,<to>`: the place among the columns shown
/// of the column moved, and of the one it goes in front of, or their number for the end.
pub const MOVE_COLUMN_ACTION: &str = "_antilia-move-column";

/// The action that tells the widths of the columns shown, whose field [`VALUE_FIELD`] holds `<id>:<pixels>` for each,
/// separated by commas.
pub const RESIZE_COLUMNS_ACTION: &str = "_antilia-resize-columns";

/// The start of the names of the table's own actions, which the application's may not take.
pub const RESERVED_ACTION_PREFIX: &str = "_";

/// The function of the table's module that scrolls a table back to its first row: `antilia-table-top({ id })`.
pub const TOP_CALL: &str = "antilia-table-top";

/// The call that moves the rows an answer adds to an infinite table (#1010) to their place.
const ADDED_CALL: &str = "antilia-table-added";

/// The field of the [`MORE_ACTION`] that holds the key of the last row the browser shows.
const LAST_FIELD: &str = "last";

/// The rows a page shows when the reading is not told otherwise.
const ROWS_PER_PAGE: u64 = 20;

/// The most rows a page shows that the user chose.
const MOST_PER_PAGE: u64 = 1000;

/// The longest value of a choice the table reads.
const MOST_VALUE: usize = 20;

/// The longest action and key, in bytes, that reach [`AntiliaTable::on_not_found_action`].
const MOST_NOT_FOUND: usize = 1024;

/// The longest value of the column chooser's action, as its module sends it.
const MOST_CHOSEN: usize = 256;

/// The longest value of the action that tells the widths of the columns.
pub(crate) const MOST_WIDTHS: usize = 4096;

/// The share of the table's width of the selection's column, when its columns have shares.
const SELECTION_SHARE: f64 = 0.4;

/// The narrowest the column of the check boxes is among columns with shares, in pixels.
const SELECTION_LEAST: &str = "32";

/// The width of the empty cell after the last column.
const FILLER_WIDTH: &str = "3em";
/// [`FILLER_WIDTH`] among columns resized in pixels, the only unit the columns' module restores.
const FILLER_PIXELS: &str = "48px";
/// The share of the table's width of the column a component adds, the CRUD panel's actions, when its columns have shares,
/// for each of its icon buttons, and the least.
const EXTRAS_SHARE: (f64, f64) = (0.55, 1.1);

/// The narrowest the column a component adds is, in pixels, for each of its icon buttons and around them.
const EXTRAS_LEAST: (u32, u32) = (32, 16);

/// How many icon buttons the cells of `template` hold.
fn buttons(template: &str) -> u32 {
    u32::try_from(template.matches("data-dt-action=").count()).unwrap_or(u32::MAX)
}

/// The narrowest the column a component adds, of the cells' `template`, is, so that its buttons show side by side.
fn extras_least(template: &str) -> u32 {
    let (each, around) = EXTRAS_LEAST;
    each.saturating_mul(buttons(template)).saturating_add(around)
}

/// Whether the column a component adds keeps its least width among `cells`: columns laid out by their content are all
/// scaled to a narrow parent, unless one has a least width (#1032).
fn extras_keep<R>(cells: &[Cells<'_, R>]) -> bool {
    cells
        .iter()
        .filter_map(|cells| cells.header)
        .any(|(_, column)| column.share().is_some() || column.least_width().is_some())
}

/// The most rows an infinite table shows when the reading is not told otherwise.
const MOST_ROWS: u64 = 500;

/// The attribute of the table's element that the table's module finds its tables by.
const TABLE_ATTRIBUTE: &str = "data-antilia-table";

/// The CSS class of the table of the rows in a body of a height.
const ROWS_CLASS: &str = "ant-data-table-rows";
/// The attribute of an element Bails' client veils for the calls from inside it.
const VEIL_ATTRIBUTE: &str = "data-bails-veil";

/// The CSS class of the row of an infinite table that holds its «Show more» link.
const MORE_CLASS: &str = "ant-data-table-more";

/// The handler of a row's action.
type ActionHandler<S, R> = dyn Fn(&mut S, &R, &mut EventContext<'_>) + Send + Sync;

/// The actions of the rows, with their names.
type Actions<S, R> = Vec<(Cow<'static, str>, Box<ActionHandler<S, R>>)>;

/// What [`AntiliaTable::on_not_found_action`] runs.
type NotFoundHandler<S, R> = dyn Fn(&mut S, &str, &str, Option<&R>, &mut EventContext<'_>) + Send + Sync;

/// What [`AntiliaTable::row_attributes`] asks of each row.
type RowAttributesFn<R> = dyn Fn(&R) -> TagAttributes + Send + Sync;

/// What [`AntiliaTable::withhold`] adds to the actions of a row.
type WithheldFn<R> = dyn Fn(&R, RowActions) -> RowActions + Send + Sync;

/// What [`AntiliaTable::row_actions`] asks of each row.
type RowActionsFn<R> = dyn Fn(&R) -> RowActions + Send + Sync;

/// The function that gives the rows the page loaded.
type RowsFn<S, R> = dyn for<'s> Fn(&'s S) -> &'s TableData<R> + Send + Sync;

/// What builds the component of a cell from its row ([`AntiliaTable::component_cells`]).
type CellFn<S, R> = dyn Fn(&R) -> Box<dyn Component<S>> + Send + Sync;

/// A column whose cells are components.
struct CellComponents<S, R> {
    column: Cow<'static, str>,
    build: Box<CellFn<S, R>>,
    /// Whether the type of the components is [handleless](Component::handleless).
    handleless: bool,
}

/// The segment of the paths of the components of the cells, `<table>:rows:<key>:<column>`.
pub(crate) const ROWS_SEGMENT: &str = "rows";

/// The id of the table's search ([`AntiliaTable::search`]), its child.
const SEARCH_SEGMENT: &str = "search";

/// The start of the ids of the page's own toolbars, the table's children `toolbar0`, `toolbar1`, …
const TOOLBAR_SEGMENT: &str = "toolbar";

#[bails::template("cells.html")]
struct CellsView;

/// The element the component of a cell renders in.
pub(crate) fn cell_markup() -> &'static Markup {
    <CellsView<(), ()> as bails::Template>::markup()
        .find("cell")
        .unwrap_or_else(|| panic!("cells.html has no `cell`"))
}

/// The element the component of a toolbar of the page's own renders in.
fn toolbar_markup() -> &'static Markup {
    <CellsView<(), ()> as bails::Template>::markup()
        .find("toolbar")
        .unwrap_or_else(|| panic!("cells.html has no `toolbar`"))
}

/// The id of the element of the rows of the table `id` that is veiled for their calls.
fn rows_id(id: &str) -> String {
    format!("{id}-rows")
}

fn write_rows_veil(out: &mut HtmlWriter, id: Option<&str>) {
    if let Some(id) = id {
        out.attribute("id", id);
        out.attribute(VEIL_ATTRIBUTE, "");
    }
}

/// A toolbar of the page's own.
struct PageToolbar<S> {
    id: String,
    below: bool,
    component: Box<dyn Component<S>>,
}

/// What a component built on the table adds to it when it renders it: the CRUD panel its actions (#155).
pub(crate) struct Extras<'a, S> {
    /// A CSS class of the table's element.
    pub(crate) class: &'static str,
    /// A column after those of the table's HTML, if any: its CSS class, the text of its header and the template of
    /// its cells.
    pub(crate) column: Option<(&'static str, String, String)>,
    /// The column of the table's HTML that column follows, if shown; else it comes first, or last when `None`.
    pub(crate) after: Option<&'a str>,
    /// What the navigation shows before its paging, or after its actions.
    pub(crate) prefix: Option<Prefix<'a, S>>,
}

/// A child of the table its navigation shows, with its element: its search.
pub(crate) struct Prefix<'a, S> {
    pub(crate) id: &'a str,
    pub(crate) component: &'a dyn Component<S>,
    pub(crate) markup: &'a Markup,
    /// Whether it comes after the table's actions, the last of them, rather than before the paging.
    pub(crate) after_actions: bool,
}

impl<S> Clone for Prefix<'_, S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Prefix<'_, S> {}

impl<S> Prefix<'_, S> {
    /// Writes it, where a table's veil covers its rows alone for the events it sends, when `veiled` says so.
    fn write(&self, id: &str, veiled: bool, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let out = cx.out();
        out.markup("<div class=\"ant-data-table-navigation-prefix\"");
        if veiled {
            out.attribute(VEIL_ATTRIBUTE, &rows_id(id));
        }
        out.markup(">");
        cx.render_child(self.id, self.component, self.markup, state)?;
        cx.out().markup("</div>");
        Ok(())
    }
}

/// What the table shows that its navigation tells: the table's id, its rows, its state, how many cells wide it is,
/// its look and its columns.
struct Shown<'a, R, F: 'static> {
    id: &'a str,
    data: &'a TableData<R>,
    kept: &'a Kept<F>,
    width: &'a str,
    look: &'a Look,
    layout: &'a Layout,
}

/// How the user may arrange the table's columns (#410).
struct Arranging {
    /// Whether the navigation has a column chooser.
    chooser: bool,
    /// The key of the chooser's label among the page's texts.
    chooser_label: Cow<'static, str>,
    chooser_icon: Icon,
    /// Whether the movable columns have a handle that moves them.
    moving: bool,
    resizing: Option<Resizing>,
    /// The narrowest a column is resized to, in pixels.
    min_width: Option<u16>,
    /// Whether the table is as wide as its parent, else as its columns.
    fill: bool,
    kept: Option<KeptColumns>,
}

impl Default for Arranging {
    fn default() -> Self {
        Self {
            chooser: false,
            chooser_label: Cow::Borrowed("antilia-table-columns"),
            chooser_icon: COLUMNS,
            moving: false,
            resizing: Some(Resizing::Stretch),
            min_width: None,
            fill: false,
            kept: None,
        }
    }
}

/// How the table lays its columns out as it renders: the widths of the cells of its header row, if it sizes them,
/// whether it is as wide as its parent, and the columns of its chooser.
#[derive(Default)]
struct Layout {
    /// The width of each column shown, of `data-dt-width`, when the table has a `colgroup` of its own.
    widths: Option<Vec<Option<String>>>,
    fill: bool,
    /// The id of each column the chooser offers, the text of its header and whether it is shown.
    chooser: Vec<(String, String, bool)>,
}

/// The data of a table's footer row, which the columns' footer templates are filled with (`data-footer`): the totals
/// of the rows a filter keeps, say, read from the database as a [`DataProvider`] reads the rows. A [`Reading`] reads
/// it with the rows ([`Reading::load_with_footer`]).
pub trait Footer<F>: Send + Sync {
    /// The footer's data for the rows `filter` keeps, `count` of them, as JSON.
    fn footer(&self, filter: &F, count: u64, cx: &PageContext<'_>) -> impl Future<Output = Result<Value>> + Send;
}

/// How many of a table's rows may be selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Selection {
    /// None.
    #[default]
    None,
    /// One at a time: selecting a row leaves the others unselected.
    One,
    /// Any number, those shown at once too.
    Many,
}

/// How the page's [`load`](bails::DataPage::load) reads the rows of an [`AntiliaTable`]: twenty a page by default,
/// a page at a time, in the state's sort. See the [module](self).
///
/// ```
/// use antilia_widgets::table::{Reading, TableData, TableState};
/// use bails::data::{DataProvider, Query};
/// use bails::{Keyed, PageContext, Result};
///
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
/// async fn load(orders: &TableState, cx: &PageContext<'_>) -> Result<TableData<Order>> {
///     Reading::new().per_page(50).sortable(["customer", "total"]).load(&Orders, orders, cx).await
/// }
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    per_page: u64,
    infinite: bool,
    most: u64,
    sortable: Option<Vec<Cow<'static, str>>>,
}

impl Default for Reading {
    fn default() -> Self {
        Self::new()
    }
}

impl Reading {
    /// Twenty rows a page, a page at a time, in the state's sort.
    pub fn new() -> Self {
        Self {
            per_page: ROWS_PER_PAGE,
            infinite: false,
            most: MOST_ROWS,
            sortable: None,
        }
    }

    /// `rows` rows a page, at least one, until the user chose how many ([`TableState::per_page`]); and as many more at
    /// a time when the table is [infinite](Self::infinite).
    pub fn per_page(mut self, rows: u64) -> Self {
        self.per_page = rows.max(1);
        self
    }

    /// The rows in one list, which grows by the next page of them when the user scrolls to its end, instead of a page
    /// at a time: for an infinite table, whose state's page is the last page the list shows.
    pub fn infinite(mut self) -> Self {
        self.infinite = true;
        self
    }

    /// An infinite table shows `rows` rows at most, at least a page: what one request reads, whatever page its state
    /// shows; 500 by default. The list ends there.
    pub fn most(mut self, rows: u64) -> Self {
        self.most = rows.max(1);
        self
    }

    /// The rows are sorted by the state's sort only when its key is one of `keys`, those the table's columns sort by
    /// ([`Column::sortable`]); in the provider's own order otherwise (#151). Without it, the provider gets the state's
    /// sort as it is, as the core's table gives it ([`DataProvider::rows`]).
    pub fn sortable<K: Into<Cow<'static, str>>>(mut self, keys: impl IntoIterator<Item = K>) -> Self {
        self.sortable = Some(keys.into_iter().map(Into::into).collect());
        self
    }

    /// The sort `table` asks for, as the reading takes it.
    fn sort_of<'t, F>(&self, table: &'t bails::table::TableState<F>) -> Option<&'t Sort> {
        table.sort().filter(|sort| self.sorts_by(&sort.key))
    }

    /// Whether the reading takes a sort by `key`.
    pub(crate) fn sorts_by(&self, key: &str) -> bool {
        self.sortable
            .as_ref()
            .is_none_or(|keys| keys.iter().any(|own| own == key))
    }

    /// The rows a page of `state` shows.
    fn per_page_of<T: AsTableState + ?Sized>(&self, state: &T) -> u64 {
        state
            .selection()
            .and_then(TableState::per_page)
            .filter(|rows| (1..=MOST_PER_PAGE).contains(rows))
            .unwrap_or(self.per_page)
    }

    /// Reads the rows `state` asks for from `provider`: how many its filter keeps, then those of its page, the last
    /// one when its page is past it; of an infinite table, those of its first pages up to its page, up to
    /// [`most`](Self::most).
    pub async fn load<P, T>(&self, provider: &P, state: &T, cx: &PageContext<'_>) -> Result<TableData<P::Row>>
    where
        P: DataProvider,
        T: AsTableState<Filter = P::Filter> + ?Sized,
    {
        let table = state.table();
        let per_page = self.per_page_of(state);
        let count = provider.count(table.filter(), cx).await?;
        let page = table.page_shown(count, per_page);
        let (first, length) = if self.infinite {
            (0, page.saturating_add(1).saturating_mul(per_page).min(self.most))
        } else {
            (page.saturating_mul(per_page), per_page)
        };
        let rows = if count == 0 {
            Vec::new()
        } else {
            let query = Query::new(first, length, self.sort_of(table), table.filter());
            provider.rows(&query, cx).await?
        };
        let more = self.infinite && length < count && length < self.most;
        Ok(TableData {
            rows,
            count,
            page,
            per_page,
            infinite: self.infinite,
            more,
            footer: None,
        })
    }

    /// What the event sent to `target` needs of the rows before its handler runs, for
    /// [`DataPage::load_for_event`](bails::DataPage::load_for_event) (#1678), `path` being the path of the
    /// [`AntiliaTable`] that shows them: nothing for a sort, the [search](AntiliaTable::search), the columns the user
    /// shows, moves or resizes, and the cancel of a confirmation; how many rows there are for another page or other
    /// rows a page. `None` for any other event, whose handler may read the rows: they are to be loaded, as
    /// [`load`](Self::load) does.
    ///
    /// The page's own handlers of those events see the table without its rows: those of
    /// [`on_navigation`](AntiliaTable::on_navigation), [`on_columns`](AntiliaTable::on_columns) and
    /// [`on_columns_resized`](AntiliaTable::on_columns_resized), and that of
    /// [`on_selection`](AntiliaTable::on_selection) when a sort or another page clears the selection. A page whose
    /// handlers read the rows there does not use it.
    ///
    /// ```
    /// # use bails::data::{DataProvider, Query};
    /// # use bails::{ComponentPath, Keyed, PageContext, Result};
    /// # use antilia_widgets::table::{Reading, TableData, TableState};
    /// # #[derive(Clone)] struct Order { id: u32 }
    /// # impl Keyed for Order { type Key = u32; fn key(&self) -> u32 { self.id } }
    /// # struct Orders;
    /// # impl DataProvider for Orders {
    /// #     type Row = Order;
    /// #     type Filter = ();
    /// #     async fn count(&self, _: &(), _: &PageContext<'_>) -> Result<u64> { Ok(0) }
    /// #     async fn rows(&self, _: &Query<'_, ()>, _: &PageContext<'_>) -> Result<Vec<Order>> { Ok(vec![]) }
    /// #     async fn row(&self, _: &u32, _: &PageContext<'_>) -> Result<Option<Order>> { Ok(None) }
    /// # }
    /// // The page's `load` and `load_for_event`, of a table at `orders`.
    /// async fn load(orders: &TableState, cx: &PageContext<'_>) -> Result<TableData<Order>> {
    ///     Reading::new().load(&Orders, orders, cx).await
    /// }
    ///
    /// async fn load_for_event(
    ///     orders: &TableState,
    ///     target: &ComponentPath,
    ///     cx: &PageContext<'_>,
    /// ) -> Result<Option<TableData<Order>>> {
    ///     Reading::new().load_for_event(&Orders, orders, "orders", target, cx).await
    /// }
    /// ```
    pub async fn load_for_event<P, T>(
        &self,
        provider: &P,
        state: &T,
        path: &str,
        target: &ComponentPath,
        cx: &PageContext<'_>,
    ) -> Result<Option<TableData<P::Row>>>
    where
        P: DataProvider,
        T: AsTableState<Filter = P::Filter> + ?Sized,
    {
        Ok(match Needs::of(path, target, cx.event()) {
            Needs::Nothing => Some(self.without_rows(state, None)),
            Needs::Count => {
                let count = provider.count(state.table().filter(), cx).await?;
                Some(self.without_rows(state, Some(count)))
            }
            Needs::Rows => None,
        })
    }

    /// The data of `state` without its rows, of `count` the filter keeps when they were counted.
    pub(crate) fn without_rows<T, R>(&self, state: &T, count: Option<u64>) -> TableData<R>
    where
        T: AsTableState + ?Sized,
    {
        let table = state.table();
        let per_page = self.per_page_of(state);
        let page = count.map_or(table.page(), |count| table.page_shown(count, per_page));
        TableData {
            infinite: self.infinite,
            ..TableData::new(Vec::new(), count.unwrap_or(0), page, per_page)
        }
    }

    /// Reads the rows as [`load`](Self::load) does, and the data of the table's footer that `footer` gives for them.
    pub async fn load_with_footer<P, T, Ft>(
        &self,
        provider: &P,
        state: &T,
        footer: &Ft,
        cx: &PageContext<'_>,
    ) -> Result<TableData<P::Row>>
    where
        P: DataProvider,
        T: AsTableState<Filter = P::Filter> + ?Sized,
        Ft: Footer<P::Filter>,
    {
        let data = self.load(provider, state, cx).await?;
        let footer = footer.footer(state.table().filter(), data.count, cx).await?;
        Ok(data.with_footer(footer))
    }
}

/// What an event's handler needs of a table's rows (#1678).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Needs {
    Nothing,
    /// How many there are.
    Count,
    Rows,
}

impl Needs {
    /// What `event`, sent to `target`, needs of the rows of the [`AntiliaTable`] at `table`.
    pub(crate) fn of(table: &str, target: &ComponentPath, event: Option<&Event>) -> Self {
        let Some(inside) = target.as_str().strip_prefix(table) else {
            return Self::Rows;
        };
        if !inside.is_empty() {
            let search = inside.strip_prefix(':').and_then(|inside| inside.split(':').next());
            return if search == Some(SEARCH_SEGMENT) {
                Self::Nothing
            } else {
                Self::Rows
            };
        }
        // One the table refuses is left to it.
        let Some(Ok(Some((action, _)))) = event.map(requested) else {
            return Self::Rows;
        };
        match action.as_str() {
            CANCEL_ACTION | SHOW_COLUMNS_ACTION | MOVE_COLUMN_ACTION | RESIZE_COLUMNS_ACTION => Self::Nothing,
            FIRST_PAGE_ACTION | PREVIOUS_PAGE_ACTION | NEXT_PAGE_ACTION | LAST_PAGE_ACTION | ROWS_PER_PAGE_ACTION
            | RECOUNT_ACTION => Self::Count,
            action if action.starts_with(SORT_ACTION_PREFIX) => Self::Nothing,
            action if action.starts_with(PAGE_ACTION_PREFIX) => Self::Count,
            _ => Self::Rows,
        }
    }
}

/// The rows of an [`AntiliaTable`] loaded for one request, with how many rows its filter keeps and its footer: what a
/// page's [`load`](bails::DataPage::load) reads with a [`Reading`] and keeps in its data, never in its state.
#[derive(Clone, Debug, PartialEq)]
pub struct TableData<R> {
    rows: Vec<R>,
    count: u64,
    page: u64,
    per_page: u64,
    infinite: bool,
    more: bool,
    footer: Option<Value>,
}

impl<R> Default for TableData<R> {
    /// No rows at all: a table that shows "no records".
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            count: 0,
            page: 0,
            per_page: ROWS_PER_PAGE,
            infinite: false,
            more: false,
            footer: None,
        }
    }
}

impl<R> TableData<R> {
    /// The rows of `page`, counting from 0, of `count` rows the filter keeps, `per_page` a page: what
    /// [`Reading::load`] reads, for a table whose rows are at hand, and for tests.
    pub fn new(rows: Vec<R>, count: u64, page: u64, per_page: u64) -> Self {
        Self {
            rows,
            count,
            page,
            per_page: per_page.max(1),
            infinite: false,
            more: false,
            footer: None,
        }
    }

    /// The same data, whose footer row is filled with `footer`.
    pub fn with_footer(mut self, footer: Value) -> Self {
        self.footer = Some(footer);
        self
    }

    /// The rows shown.
    pub fn rows(&self) -> &[R] {
        &self.rows
    }

    /// How many rows the filter keeps, on every page.
    pub fn count(&self) -> u64 {
        self.count
    }

    /// The page shown, counting from 0: the one the state asks for, or the last one when that is past it; of an
    /// infinite table, the last page its list shows.
    pub fn page(&self) -> u64 {
        self.page
    }

    /// How many pages the rows fill; 0 when there are none.
    pub fn pages(&self) -> u64 {
        self.count.div_ceil(self.per_page)
    }

    /// How many rows a page shows.
    pub fn per_page(&self) -> u64 {
        self.per_page
    }

    /// The place of the first row shown among all those the filter keeps, counting from 0: 0 for an infinite table.
    pub fn first(&self) -> u64 {
        if self.infinite {
            0
        } else {
            self.page.saturating_mul(self.per_page)
        }
    }

    /// Whether the rows are those of an infinite table.
    pub fn is_infinite(&self) -> bool {
        self.infinite
    }

    /// Whether an infinite table has more rows to show.
    pub fn has_more(&self) -> bool {
        self.more
    }

    /// The index of the first row of the last page an infinite table shows.
    pub(crate) fn last_added(&self) -> usize {
        usize::try_from(self.page.saturating_mul(self.per_page)).map_or(self.rows.len(), |at| at.min(self.rows.len()))
    }

    /// The data of the footer row, if the reading read one.
    pub fn footer(&self) -> Option<&Value> {
        self.footer.as_ref()
    }
}

impl<R: Keyed> TableData<R> {
    /// The row shown whose key shows as `key`: how an event finds the row it was sent for, among those the page loaded
    /// for the state, never from the key alone.
    pub fn find(&self, key: &str) -> Option<&R> {
        self.rows.iter().find(|row| row.key().to_string() == key)
    }

    /// How many of these rows the browser shows, as `event` says, when they are the first ones (#1523).
    pub(crate) fn first_shown(&self, event: &Event) -> Option<usize> {
        let form = event.form();
        let shown = form.get(json::SHOWN_FIELD)?.parse::<usize>().ok()?;
        let last = form.get(LAST_FIELD)?;
        let are_first = match shown.checked_sub(1) {
            Some(at) => self.rows.get(at)?.key().to_string() == last,
            None => last.is_empty(),
        };
        are_first.then_some(shown)
    }

    /// Whether the browser, as `event` says, shows these rows, so that the next ones can be added after them (#1010).
    pub(crate) fn are_shown(&self, event: &Event) -> bool {
        let form = event.form();
        form.get(json::SHOWN_FIELD) == Some(self.rows.len().to_string().as_str())
            && self
                .rows
                .last()
                .is_some_and(|row| form.get(LAST_FIELD) == Some(row.key().to_string().as_str()))
    }
}

/// Renders `table`, named by its [`Handle`](bails::Handle) (#1377) or its path, again, once the Ajax answer of the
/// event is applied, and scrolls it back to its first row: after a handler changed what the table shows, its filter or
/// its page, or the rows themselves. The page reads them for the state as the event leaves it. The table's own actions
/// that change its page do it.
pub fn reload(cx: &mut EventContext<'_>, table: &(impl NamedRef + ?Sized)) {
    let table = table.to_address();
    cx.add_named(table.clone());
    cx.call_on_named(table, TOP_CALL, |id| vec![json!({ "id": id })]);
}

/// Answers with the child `segment` of the component at `path` alone, which holds what comes after the rows shown, and
/// has `call` move it to its place (#1010).
pub(crate) fn add_after(cx: &mut EventContext<'_>, path: &str, segment: &str, call: &str) {
    cx.insert_path(format!("{path}{}{segment}", ComponentPath::SEPARATOR), path, None);
    cx.call(call, vec![json!({ "id": markup_id(path) })]);
}

fn markup_id(path: &str) -> String {
    format!("{}{path}", ComponentPath::MARKUP_ID_PREFIX)
}

/// What a handler gives a table of JSON rows (#660).
enum RowsAgain<R> {
    Row(R),
    Rows(Vec<R>, u64),
}

/// Gives `table`, a table of JSON rows named by its [`Handle`](bails::Handle) (#1377) or its path, the row `row` again
/// (#660), of the table's own type of rows, once the event is handled: its module shows it in place of the row of its
/// key, if it shows one, as the table writes it, its actions hidden or disabled. A row longer than [`ANSWER_MOST`] has
/// the module fetch the rows instead; a table of other rows renders again. An error of kind
/// [`Internal`](ErrorKind::Internal) when `table` is a path that is no component's; a handle no component carries fails
/// the event.
pub fn row_again<R: Send + Sync + 'static>(
    cx: &mut EventContext<'_>,
    table: &(impl NamedRef + ?Sized),
    row: R,
) -> Result<()> {
    announce_again(cx, table.to_address(), RowsAgain::Row(row))
}

/// Gives `table`, a table of JSON rows named as for [`row_again`], the rows of its page inline (#660), of the table's
/// own type of rows, `count` of them kept by its filter, once the event is handled: its module shows them in place of
/// those it shows. More than [`MOST_ROWS_ASKED`] rows, or longer than [`ANSWER_MOST`], have the module fetch the rows
/// instead; a table of other rows renders again. Its errors are those of [`row_again`].
pub fn rows_again<R: Send + Sync + 'static>(
    cx: &mut EventContext<'_>,
    table: &(impl NamedRef + ?Sized),
    rows: Vec<R>,
    count: u64,
) -> Result<()> {
    announce_again(cx, table.to_address(), RowsAgain::Rows(rows, count))
}

fn announce_again<R: Send + Sync + 'static>(
    cx: &mut EventContext<'_>,
    table: Address,
    again: RowsAgain<R>,
) -> Result<()> {
    let reach = match table {
        Address::Path(path) => Reach::Component(ComponentPath::parse(&path).map_err(|error| {
            Error::new(ErrorKind::Internal, format!("`{path}` is no component's path")).with_source(error)
        })?),
        Address::Handle(handle) => Reach::Handle(handle),
    };
    cx.announce_to(reach, again);
    Ok(())
}

/// The name of the event a link of a table sends without JavaScript (#131): `action-<action>-<key>`, the action's
/// name and the row's key in the hexadecimal digits of their bytes, `action-7061-3132` for the action `pa` of the row
/// `12`; with no key, `action-7061`. An event's name holds letters, digits and `-` alone, an action and a key
/// anything.
pub fn link_event(action: &str, key: Option<&str>) -> String {
    let mut name = String::with_capacity(ACTION_EVENT.len() + 2 + 2 * (action.len() + key.map_or(0, str::len)));
    name.push_str(ACTION_EVENT);
    for part in std::iter::once(action).chain(key) {
        name.push('-');
        for byte in part.bytes() {
            name.push_str(&format!("{byte:02x}"));
        }
    }
    name
}

/// The action and the key `event` asks for: the fields of the table's [`ACTION_EVENT`], or those in the name of the
/// event of one of its links ([`link_event`]); `None` for another event; an error of kind
/// [`BadRequest`](ErrorKind::BadRequest) for an event that names no action, or one whose name the table did not write.
pub(crate) fn requested(event: &Event) -> Result<Option<(String, Option<String>)>> {
    let name = event.name();
    if name == ACTION_EVENT {
        let fields = event.form();
        let action = fields
            .get(ACTION_FIELD)
            .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the table's event names no action"))?;
        let key = fields.get(KEY_FIELD).filter(|key| !key.is_empty());
        return Ok(Some((action.to_owned(), key.map(str::to_owned))));
    }
    let Some(parts) = name.strip_prefix(ACTION_EVENT).and_then(|rest| rest.strip_prefix('-')) else {
        return Ok(None);
    };
    let malformed = || Error::new(ErrorKind::BadRequest, format!("`{name}` is no event of a table's link"));
    let mut parts = parts.split('-');
    let action = parts.next().and_then(unhex).ok_or_else(malformed)?;
    let key = match parts.next() {
        Some(key) => Some(unhex(key).ok_or_else(malformed)?),
        None => None,
    };
    if parts.next().is_some() || action.is_empty() {
        return Err(malformed());
    }
    Ok(Some((action, key.filter(|key| !key.is_empty()))))
}

/// The value of a choice that `event`, the table's [`ACTION_EVENT`], holds in its field [`VALUE_FIELD`]; an error of
/// kind [`BadRequest`](ErrorKind::BadRequest) for one longer than any the table offers.
fn chosen(event: &Event, most: usize) -> Result<Option<String>> {
    if event.name() != ACTION_EVENT {
        return Ok(None);
    }
    match event.form().get(VALUE_FIELD) {
        Some(value) if value.len() > most => Err(Error::new(
            ErrorKind::BadRequest,
            "the value of the table's event is longer than any it offers",
        )),
        value => Ok(value.map(str::to_owned)),
    }
}

/// The text whose bytes `digits` writes in hexadecimal, two digits each; `None` when it does not.
fn unhex(digits: &str) -> Option<String> {
    if !digits.len().is_multiple_of(2) || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..digits.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok())
        .collect();
    String::from_utf8(bytes?).ok()
}

/// The data table of Advanced Widgets, whose rows the page loads: see the [module](self).
///
/// ```
/// use std::borrow::Borrow;
///
/// use bails::data::{DataProvider, Query};
/// use bails::{EachChild, EventContext, InState, Keyed, Loaded, PageContext, Result, lens};
/// use antilia_widgets::fields;
/// use antilia_widgets::table::{AntiliaTable, Column, RowActions, Selection, TableData, TableState};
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
/// #[derive(Serialize, Deserialize)]
/// struct Shown {
///     orders: TableState,
///     paid: Vec<u32>,
/// }
///
/// // What the page's `load` reads with a `Reading`.
/// struct Data {
///     orders: TableData<Order>,
/// }
///
/// type View = Loaded<Shown, Data>;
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
/// let table = AntiliaTable::new(InState(lens!(Shown => orders)), |page: &View| &page.data().orders)
///     .columns(OrdersColumns {
///         customer: Column::new(fields!(Order: customer)).sortable("customer"),
///         pay: Column::new(fields!(Order: paid)),
///     })
///     .selection(Selection::Many)
///     .action("pay", |page: &mut View, order: &Order, _cx: &mut EventContext<'_>| {
///         page.paid.push(order.id);
///     })
///     .row_actions(|order: &Order| if order.paid { RowActions::new().hide("pay") } else { RowActions::new() });
/// # let _: &dyn bails::Component<View> = &table;
/// ```
pub struct AntiliaTable<S, R, F, C = ()> {
    state: Arc<dyn Lens<S, Target = Kept<F>>>,
    rows: Box<RowsFn<S, R>>,
    columns: C,
    selection: Selection,
    actions: Actions<S, R>,
    not_found: Option<Box<NotFoundHandler<S, R>>>,
    row_actions: Option<Box<RowActionsFn<R>>>,
    /// What a component adds to the actions of a row, besides those of `row_actions`.
    withheld: Option<Box<WithheldFn<R>>>,
    confirmations: Vec<(Cow<'static, str>, Confirmation<R>)>,
    look: WidgetLook<S>,
    navigating: Navigating<S>,
    arranging: Arranging,
    exports: Vec<Exporting<R, F>>,
    pushed: Option<Topic>,
    components: Vec<CellComponents<S, R>>,
    search: Option<Box<dyn Component<S>>>,
    search_after_actions: bool,
    toolbars: Vec<PageToolbar<S>>,
    json: Option<json::Json<R, F>>,
    row_hooks: RowHooks<S, R>,
    row_attributes: Option<Box<RowAttributesFn<R>>>,
}

impl<S: 'static, R: 'static> AntiliaTable<S, R, ()> {
    /// A table that keeps what it shows in the [`TableState`] that `state` points at, or in the core's
    /// [`bails::table::TableState`], which keeps no selection ([`AsTableState`]), and shows the rows `rows` reads from
    /// the tree's state, those the page's [`load`](bails::DataPage::load) read with a [`Reading`]:
    /// `|page: &View| &page.data().orders`. No columns yet, none selectable, and no actions.
    pub fn new<T, G>(state: impl Lens<S, Target = T> + 'static, rows: G) -> AntiliaTable<S, R, T::Filter>
    where
        T: AsTableState + 'static,
        G: for<'s> Fn(&'s S) -> &'s TableData<R> + Send + Sync + 'static,
    {
        AntiliaTable {
            state: Arc::new(KeptIn(state, PhantomData)),
            rows: Box::new(rows),
            columns: (),
            selection: Selection::None,
            actions: Vec::new(),
            not_found: None,
            row_actions: None,
            withheld: None,
            confirmations: Vec::new(),
            look: WidgetLook::default(),
            navigating: Navigating::default(),
            arranging: Arranging::default(),
            exports: Vec::new(),
            pushed: None,
            components: Vec::new(),
            search: None,
            search_after_actions: false,
            toolbars: Vec::new(),
            json: None,
            row_hooks: RowHooks::default(),
            row_attributes: None,
        }
    }
}

impl<S, R, F, C> AntiliaTable<S, R, F, C> {
    /// The same table, with the columns of its HTML: the struct that the `#[template]` macro writes for the table's
    /// element, with a [`Column`] of the table's rows for each, which the table visits as columns
    /// ([`EachChild`]). A struct with anything else than columns of the table's rows makes no table:
    ///
    /// ```compile_fail
    /// # use bails::{Component, InState, Keyed, Label, Loaded, lens};
    /// # use antilia_widgets::fields;
    /// # use antilia_widgets::table::{AntiliaTable, Column, TableData, TableState};
    /// # #[derive(Clone, serde::Serialize)] struct Order { id: u32 }
    /// # impl Keyed for Order { type Key = u32; fn key(&self) -> u32 { self.id } }
    /// # struct Shown { orders: TableState }
    /// # struct Data { orders: TableData<Order> }
    /// # type View = Loaded<Shown, Data>;
    /// # #[bails::template("tests/templates/kept.html")] struct KeptView;
    /// let table = AntiliaTable::new(InState(lens!(Shown => orders)), |page: &View| &page.data().orders)
    ///     .columns(kept_view::People { name: Label::new(|_: &View| "a label") });
    /// let _: &dyn Component<View> = &table;
    /// ```
    pub fn columns<D>(self, columns: D) -> AntiliaTable<S, R, F, D> {
        AntiliaTable {
            state: self.state,
            rows: self.rows,
            columns,
            selection: self.selection,
            actions: self.actions,
            not_found: self.not_found,
            row_actions: self.row_actions,
            withheld: self.withheld,
            confirmations: self.confirmations,
            look: self.look,
            navigating: self.navigating,
            arranging: self.arranging,
            exports: self.exports,
            pushed: self.pushed,
            components: self.components,
            search: self.search,
            search_after_actions: self.search_after_actions,
            toolbars: self.toolbars,
            json: self.json,
            row_hooks: self.row_hooks,
            row_attributes: self.row_attributes,
        }
    }

    /// The same table, whose navigation has a column chooser, «Columns», which shows and hides the columns that may
    /// be ([`Column::hideable`]) once its choice is applied (#410).
    pub fn column_chooser(mut self) -> Self {
        self.arranging.chooser = true;
        self
    }

    /// The same table, whose column chooser ([`column_chooser`](Self::column_chooser)) has the page's text `label` as
    /// its tooltip and accessible name, `antilia-table-columns` by default.
    pub fn column_chooser_label(mut self, label: impl Into<Cow<'static, str>>) -> Self {
        self.arranging.chooser_label = label.into();
        self
    }

    /// The same table, whose column chooser ([`column_chooser`](Self::column_chooser)) is drawn as `icon`, a grid of
    /// columns by default.
    pub fn column_chooser_icon(mut self, icon: Icon) -> Self {
        self.arranging.chooser_icon = icon;
        self
    }

    /// The same table, whose movable columns ([`Column::movable`]) the user moves by a handle in their headers,
    /// dragged by a pointer, a pen or a finger with a marker where it drops, or by the arrow keys; the others keep
    /// their places.
    pub fn movable_columns(mut self) -> Self {
        self.arranging.moving = true;
        self
    }

    /// The same table, whose columns the user resizes, but those of a fixed width ([`Column::fixed_width`]), by the
    /// right edge of their headers, dragged with a guide and the width shown, or by the arrow keys, as `resizing` says,
    /// [`Resizing::Stretch`] by default; not at all for `None` (#787).
    pub fn resizable_columns(mut self, resizing: Option<Resizing>) -> Self {
        self.arranging.resizing = resizing;
        self
    }

    /// The same table, whose columns are resized to `pixels` at the narrowest, [`MIN_WIDTH`] by default.
    pub fn min_column_width(mut self, pixels: u16) -> Self {
        self.arranging.min_width = Some(pixels);
        self
    }

    /// The same table, as wide as its parent, which its columns share by their shares ([`Column::proportion`]), or by
    /// their content; as wide as its columns for `false`, as by default. Once the user resized its columns, it is as
    /// wide as them, but when it keeps its width ([`Resizing::Fit`]).
    pub fn full_width(mut self, fill: bool) -> Self {
        self.arranging.fill = fill;
        self
    }

    /// The same table, which keeps its columns as the user arranges them in `kept`, beyond the page's state: it reads
    /// them from there when its state has none, and keeps them there whenever the user chooses, moves or resizes them,
    /// with the sort and the rows a page the user chooses, which [`KeptColumns::restore`] gives back to the page.
    pub fn keep_columns(mut self, kept: KeptColumns) -> Self {
        self.arranging.kept = Some(kept);
        self
    }

    /// The same table, whose parts take the classes of the look `look` gives from the page's state: `table
    /// table-hover` for the table in Bootstrap's. They take [the look around it](Look::around) without it (#301).
    pub fn look(mut self, look: impl Model<S, Value = Look> + 'static) -> Self {
        self.look = WidgetLook::of(look);
        self
    }

    /// Lets `selection` rows be selected: none, the default, one at a time, or many.
    pub fn selection(mut self, selection: Selection) -> Self {
        self.selection = selection;
        self
    }

    /// Runs `handler` with the state, the row and the event's context when the action `action` of a row is clicked:
    /// an element of the row with `data-dt-action="<action>"`. The row is the one its key names among those the page
    /// loaded. In place of a handler the action had.
    ///
    /// # Panics
    ///
    /// When `action` is empty, or starts with [`RESERVED_ACTION_PREFIX`], the table's own: a mistake of the code.
    pub fn action<H>(mut self, action: impl Into<Cow<'static, str>>, handler: H) -> Self
    where
        H: Fn(&mut S, &R, &mut EventContext<'_>) + Send + Sync + 'static,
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

    /// Runs `handler` with whether the row's check box of `action` is now checked: the actions `action` and
    /// `<action>_unchecked`, left out and disabled together by [`RowActions`] under `action`.
    ///
    /// # Panics
    ///
    /// As [`action`](Self::action).
    pub fn check_action<H>(self, action: impl Into<Cow<'static, str>>, handler: H) -> Self
    where
        S: 'static,
        R: 'static,
        H: Fn(&mut S, &R, bool, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        let action = action.into();
        let unchecked = format!("{action}{}", template::UNCHECKED_SUFFIX);
        let handler = Arc::new(handler);
        let on = Arc::clone(&handler);
        self.action(action, move |state, row, cx| on(state, row, true, cx))
            .action(unchecked, move |state, row, cx| handler(state, row, false, cx))
    }

    /// Runs `handler` with the state, the action, the key, the row if the page still shows it and the event's context
    /// when a row's action cannot run: the page shows no such row, no handler takes the action, or [`RowActions`] leave
    /// it out of the row or disable it, also once its question is confirmed. The table renders itself again either way.
    /// The action and the key are the browser's own words, 1024 bytes at most.
    pub fn on_not_found_action<H>(mut self, handler: H) -> Self
    where
        H: Fn(&mut S, &str, &str, Option<&R>, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.not_found = Some(Box::new(handler));
        self
    }

    /// Asks `confirmation` in the table's overlay before the row's action `action` runs (#594): its handler runs once
    /// the user confirms, on the row the page then shows, if the action is still neither left out of it nor disabled on
    /// it. The table keeps the question in its [`TableState`], not in the core's. A check box's action
    /// ([`check_action`](Self::check_action)) asks the same, checked or unchecked. An action without a handler fails
    /// the page as the table renders (#1732): the one meant would run without the question.
    pub fn confirm(mut self, action: impl Into<Cow<'static, str>>, confirmation: Confirmation<R>) -> Self {
        let action = action.into();
        self.confirmations.retain(|(other, _)| *other != action);
        self.confirmations.push((action, confirmation));
        self
    }

    /// Leaves out of each row, or disables on it, the actions `actions` gives for it: the server leaves their elements
    /// out of the row or disables them, and the table refuses them for the row. An action the table neither
    /// handles nor shows fails the page as the table renders (#1732): the one meant would still be allowed on the row.
    pub fn row_actions<A>(mut self, actions: A) -> Self
    where
        A: Fn(&R) -> RowActions + Send + Sync + 'static,
    {
        self.row_actions = Some(Box::new(actions));
        self
    }

    /// Lets the user choose how many rows a page shows among `choices`, in the navigation; the page's
    /// [`Reading`] reads as many as the state keeps ([`TableState::per_page`]), its own until the user chose.
    pub fn rows_per_page(mut self, choices: impl IntoIterator<Item = u64>) -> Self {
        self.navigating.choices = choices
            .into_iter()
            .filter(|rows| (1..=MOST_PER_PAGE).contains(rows))
            .collect();
        self
    }

    /// Whether the user may choose `rows` rows a page.
    pub fn offers(&self, rows: u64) -> bool {
        self.navigating.choices.contains(&rows)
    }

    /// Shows the navigation at `place`: above the headers, the default, below the rows or both.
    pub fn navigation(mut self, place: Place) -> Self {
        self.navigating.place = place;
        self
    }

    /// Shows the bar that offers to select every row, once a page's are, at `place`: above the headers, below the
    /// rows or both; none by default.
    pub fn selection_bar(mut self, place: Place) -> Self {
        self.navigating.bar = Some(place);
        self
    }

    /// Shows the links of `count` pages around the one shown between «previous» and «next»: 10 by default, 0 for
    /// none, 100 at most.
    pub fn page_links(mut self, count: u64) -> Self {
        self.navigating.page_links = count.min(MAX_PAGE_LINKS);
        self
    }

    /// Shows the navigator also for one page or none, its links disabled.
    pub fn navigator_always(mut self) -> Self {
        self.navigating.navigator_always = true;
        self
    }

    /// Says in the navigation how many rows are selected, with a button that leaves them unselected.
    pub fn selection_count(mut self) -> Self {
        self.navigating.count = true;
        self
    }

    /// The same table, whose button next to the count of the selection ([`selection_count`](Self::selection_count))
    /// is drawn as `icon`, a bin by default.
    pub fn selection_clear_icon(mut self, icon: Icon) -> Self {
        self.navigating.clear_icon = icon;
        self
    }

    /// Whether the selection is cleared when the table shows another page: it is kept by default.
    /// Sorting clears it either way.
    pub fn clear_selection_on_navigation(mut self, clear: bool) -> Self {
        self.navigating.clear_on_turn = clear;
        self
    }

    /// Whether a veil with a spinner covers the table while its calls take a while, in place of the page's: it does
    /// by default.
    pub fn veil(mut self, veil: bool) -> Self {
        self.navigating.veil = veil;
        self
    }

    /// Whether the veil covers the rows alone for their own calls: a row's action or check box, the next rows and the
    /// search. It does by default; else the table's [`veil`](Self::veil) covers them.
    pub fn rows_veil(mut self, veil: bool) -> Self {
        self.navigating.rows_veil = veil;
        self
    }

    /// Runs `handler` with the state and the event's context once the selection changed.
    pub fn on_selection<H>(mut self, handler: H) -> Self
    where
        H: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.navigating.on_selection = Some(Box::new(handler));
        self
    }

    /// Runs `handler` once the user turned a page, sorted the rows or chose the rows a page shows, before the rows
    /// are read again.
    pub fn on_navigation<H>(mut self, handler: H) -> Self
    where
        H: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.navigating.on_navigation = Some(Box::new(handler));
        self
    }

    /// Runs `handler` once the user chose the columns shown or moved one.
    pub fn on_columns<H>(mut self, handler: H) -> Self
    where
        H: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.navigating.on_columns = Some(Box::new(handler));
        self
    }

    /// Runs `handler` once the user resized the columns, whose widths the table's state holds
    /// ([`ColumnsState::widths`]).
    pub fn on_columns_resized<H>(mut self, handler: H) -> Self
    where
        H: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.navigating.on_columns_resized = Some(Box::new(handler));
        self
    }

    /// Shows the rows in a body of `height`, which scrolls under the headers in Advanced Widgets' scroll bars; `None`
    /// for the height of the rows.
    pub fn body_height(mut self, height: Option<BodyHeight>) -> Self {
        self.navigating.height = height;
        self
    }

    /// Adds `action` to the table's navigation, which runs `handler` with the state and the event's context.
    ///
    /// # Panics
    ///
    /// When the action's name is empty, or starts with [`RESERVED_ACTION_PREFIX`], the table's own: a mistake of the
    /// code.
    pub fn toolbar_action<H>(self, action: ToolbarAction, handler: H) -> Self
    where
        H: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.waiting_toolbar_action(action, move |state: &mut S, cx: &mut EventContext<'_>| {
            handler(state, cx);
            Box::pin(ready(()))
        })
    }

    /// Adds `action` to the table's navigation, in place of one of the same name, which runs `handler` with the state
    /// and the event's context and waits for the future it gives: for an action that reads or writes a store, or takes
    /// a while.
    ///
    /// ```
    /// # use bails::{EventContext, InState, Loaded, lens};
    /// # use antilia_widgets::table::{AntiliaTable, PLUS, TableData, TableState, ToolbarAction};
    /// # #[derive(Clone, serde::Serialize)] struct Order { id: u32 }
    /// # impl bails::Keyed for Order { type Key = u32; fn key(&self) -> u32 { self.id } }
    /// # struct Shown { orders: TableState }
    /// # struct Data { orders: TableData<Order> }
    /// # type View = Loaded<Shown, Data>;
    /// # async fn archived() -> u64 { 3 }
    /// let archive = ToolbarAction::new("archive", "orders-archive", PLUS);
    /// let table = AntiliaTable::new(InState(lens!(Shown => orders)), |page: &View| &page.data().orders)
    ///     .waiting_toolbar_action(archive, |_: &mut View, cx: &mut EventContext<'_>| {
    ///         Box::pin(async move {
    ///             let orders = archived().await;
    ///             cx.info(format!("{orders} orders archived"));
    ///         })
    ///     });
    /// # let _: &dyn bails::Component<View> = &table;
    /// ```
    ///
    /// # Panics
    ///
    /// When the action's name is empty, or starts with [`RESERVED_ACTION_PREFIX`], the table's own: a mistake of the
    /// code.
    pub fn waiting_toolbar_action<H>(mut self, action: ToolbarAction, handler: H) -> Self
    where
        H: for<'a, 'c> Fn(&'a mut S, &'a mut EventContext<'c>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        let name = action.name();
        assert!(
            !name.is_empty() && !name.starts_with(RESERVED_ACTION_PREFIX),
            "`{name}` cannot be the name of a table's action: it is empty, or the table's own"
        );
        let at = self
            .navigating
            .toolbar
            .iter()
            .position(|(other, _)| other.name() == name);
        let entry: (ToolbarAction, Box<ToolbarHandler<S>>) = (action, Box::new(handler));
        match at {
            Some(at) => self.navigating.toolbar[at] = entry,
            None => self.navigating.toolbar.push(entry),
        }
        self
    }

    /// Adds `toolbar` in a row of its own above the headers, below the navigation, the selection bar and the toolbars
    /// added before it: the table's child `toolbar<n>`, `n` counting the page's toolbars from 0.
    pub fn top_toolbar(self, toolbar: impl Component<S> + 'static) -> Self {
        self.page_toolbar(false, Box::new(toolbar))
    }

    /// Adds `toolbar` in a row of its own below the rows and the footer, above the selection bar and the navigation:
    /// a child of the table, named as those of [`top_toolbar`](Self::top_toolbar).
    pub fn bottom_toolbar(self, toolbar: impl Component<S> + 'static) -> Self {
        self.page_toolbar(true, Box::new(toolbar))
    }

    fn page_toolbar(mut self, below: bool, component: Box<dyn Component<S>>) -> Self {
        let id = format!("{TOOLBAR_SEGMENT}{}", self.toolbars.len());
        self.toolbars.push(PageToolbar { id, below, component });
        self
    }

    /// Adds `export` to the table's navigation (#412): a link that downloads the rows its filter keeps, or those
    /// selected, as a file of its format, read from its provider; the table keeps one export of each format. The
    /// selected rows are read by their keys, which read back from their text.
    ///
    /// ```
    /// # use bails::{InState, Loaded, lens};
    /// # use bails::data::{DataProvider, Query};
    /// # use bails::{Keyed, PageContext, Result};
    /// # use antilia_widgets::table::{AntiliaTable, Export, TableData, TableState};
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
    /// # struct Data { orders: TableData<Order> }
    /// # type View = Loaded<Shown, Data>;
    /// let table = AntiliaTable::new(InState(lens!(Shown => orders)), |page: &View| &page.data().orders)
    ///     .export(Export::csv(Orders).file_name("orders.csv").with_footer())
    ///     .export(Export::xlsx(Orders).file_name("orders.xlsx").with_footer());
    /// # let _: &dyn bails::Component<View> = &table;
    /// ```
    pub fn export<P>(mut self, export: Export<P>) -> Self
    where
        P: DataProvider<Row = R, Filter = F> + 'static,
        R: Keyed<Key: FromStr>,
    {
        let exporting = Exporting::from(export);
        self.exports.retain(|other| other.format != exporting.format);
        self.exports.push(exporting);
        self
    }

    /// The same table, whose rows pushes to `topic` update (#413), as Advanced Widgets' grids that take rows over a
    /// web socket: the page subscribes to the topic while the table is on it, and a push that fires it with a
    /// [`RowsPush`] makes the table render again, in the page's own request, from its state and the rows the page
    /// loads, so the browser repaints in place the rows that changed. The topic may be the page's own, as a push to a
    /// [`PageKey`](bails::push::PageKey), a session's or everyone's.
    ///
    /// ```
    /// # use antilia_widgets::table::{AntiliaTable, RowsPush, TableData, TableState};
    /// # use bails::{InState, Loaded, lens};
    /// use bails::push::TopicOf;
    /// # #[derive(Clone, serde::Serialize)] struct Order { id: u32 }
    /// # impl bails::Keyed for Order { type Key = u32; fn key(&self) -> u32 { self.id } }
    /// # struct Shown { orders: TableState }
    /// # struct Rows { orders: TableData<Order> }
    /// # type View = Loaded<Shown, Rows>;
    ///
    /// const ORDERS: TopicOf<RowsPush> = TopicOf::new("orders");
    ///
    /// let table = AntiliaTable::new(InState(lens!(Shown => orders)), |page: &View| &page.data().orders)
    ///     .rows_topic(ORDERS);
    /// // Elsewhere, once the orders 4 and 9 changed: `pusher.send(ORDERS, …)`.
    /// let push = RowsPush::changed([4, 9]).fire_of(ORDERS);
    /// # let _: &dyn bails::Component<View> = &table;
    /// # let _ = push;
    /// ```
    ///
    /// A [`Topic`] whose name is known only at run time is taken too.
    pub fn rows_topic(mut self, topic: impl Into<TopicOf<RowsPush>>) -> Self {
        self.pushed = Some(topic.into().into());
        self
    }

    /// [`rows_topic`](Self::rows_topic) for a topic given as text.
    ///
    /// # Panics
    ///
    /// As [`Topic::new`], when `topic` is no topic's name: a mistake of the code.
    #[deprecated(
        since = "0.2.0",
        note = "declare the topic, `const ORDERS: TopicOf<RowsPush> = TopicOf::new(\"orders\")`, and write `.rows_topic(ORDERS)`; \
                for a name known only at run time, `.rows_topic(Topic::parse(name)?)`"
    )]
    pub fn pushed_rows(self, topic: impl Into<Cow<'static, str>>) -> Self {
        self.rows_topic(Topic::new(topic))
    }

    /// The same table, whose rows hear their presence with `hooks` (#782), each by its key, at `<table>:rows:<key>`: a
    /// row an event takes out of the page is removed, with what `hooks` keep of it, since its data may be gone. The
    /// keys must be path segments. Not for a table whose rows are [read as JSON](Self::json_rows), which hears none.
    pub fn row_hooks(mut self, hooks: RowHooks<S, R>) -> Self {
        self.row_hooks = hooks;
        self
    }

    /// The same table, whose rows' `<tr>`s have the classes and attributes `attributes` gives for them, after those of the
    /// look (#1839), as a [`DataTable`](bails::table::DataTable::row_attributes)'s: that of a message that failed, say.
    ///
    /// ```
    /// # use antilia_widgets::table::AntiliaTable;
    /// use bails::table::TagAttributes;
    /// # struct Message { failed: bool }
    /// # fn of<S: 'static, F>(table: AntiliaTable<S, Message, F>) -> AntiliaTable<S, Message, F> {
    /// table.row_attributes(|message: &Message| TagAttributes::new().class_when("failed", message.failed))
    /// # }
    /// ```
    ///
    /// A table whose rows are [read as JSON](Self::json_rows) renders an error with it: the data table module fills their
    /// cells alone.
    pub fn row_attributes(mut self, attributes: impl Fn(&R) -> TagAttributes + Send + Sync + 'static) -> Self {
        self.row_attributes = Some(Box::new(attributes));
        self
    }

    /// The same table, whose rows are JSON (#455), which the data table module of Advanced Widgets fills: the table
    /// writes a template of a row, made of its columns' templates, and its page's rows from it, as the module fills
    /// them; the module fetches the rows again from the table's resource `rows` when their page is shown, or as often
    /// as [`JsonRows::poll`] says, which reads them from the provider of `rows` in the table's state, sorted and
    /// filtered as the page reads them, a request asking for at most [`MOST_ROWS_ASKED`]. When the rows it fetched
    /// count otherwise than the table's navigation, it sends [`RECOUNT_ACTION`], and the table renders again; an
    /// [infinite](Reading::infinite) one (#660) fetches its next rows as its last row comes into sight, and its state
    /// follows them. A [push](Self::rows_topic) gives the module the rows that changed, and [`row_again`] and
    /// [`rows_again`] give it rows from a handler.
    ///
    /// The module fills a placeholder in a cell's text or in its `aria-label`, `aria-description`, `title`, `alt`,
    /// `value`, `href` or `data-antilia-copy`, or one that is a class of its own: a column whose template has a raw
    /// `{{{path}}}` or a placeholder elsewhere, and a column of [components](Self::component_cells) or of a progress
    /// bar, render an error.
    pub fn json_rows<P>(mut self, rows: JsonRows<P>) -> Self
    where
        P: DataProvider<Row = R, Filter = F> + 'static,
    {
        self.json = Some(rows.into());
        self
    }

    /// The same table, whose cells of the column `column` of its HTML are the components `build` builds from their
    /// rows, rendered on the server, instead of the column's template: a panel with links and buttons, say, which edit
    /// their row (#541). Each is at `<table>:rows:<row's key>:<column>`, and an event finds its row among those the
    /// page loaded, as the table's actions do; the rows' keys must be path segments, ASCII letters, digits, `_` and
    /// `-`. The column still sorts, hides, moves, resizes and exports as its [`Column`] says. A column the HTML has
    /// not is logged as a warning (#1707).
    pub fn component_cells<B, K>(mut self, column: impl Into<Cow<'static, str>>, build: B) -> Self
    where
        B: Fn(&R) -> K + Send + Sync + 'static,
        K: Component<S> + 'static,
    {
        let column = column.into();
        self.components.retain(|cells| cells.column != column);
        self.components.push(CellComponents {
            column,
            build: Box::new(move |row: &R| -> Box<dyn Component<S>> { Box::new(build(row)) }),
            handleless: K::handleless(),
        });
        self
    }

    /// What builds the components of the cells of the column `column`, if they are components.
    fn component_of(&self, column: &str) -> Option<&CellFn<S, R>> {
        self.components
            .iter()
            .find(|cells| cells.column == column)
            .map(|cells| cells.build.as_ref())
    }

    /// The table's state in `state`; an internal error when the lens points at nothing.
    fn table<'s>(&self, state: &'s S) -> Result<&'s Kept<F>> {
        self.state.get(state).ok_or_else(missing_state)
    }

    /// The table's state in `state`, to change; an internal error when the lens points at nothing.
    fn table_mut<'s>(&self, state: &'s mut S) -> Result<&'s mut Kept<F>> {
        self.state.get_mut(state).ok_or_else(missing_state)
    }

    /// The table's state with its selection, to change: an internal error when the lens points at nothing, or at a
    /// state that keeps no selection.
    fn selection_mut<'s>(&self, state: &'s mut S) -> Result<&'s mut TableState<F>> {
        self.table_mut(state)?.selection_mut().ok_or_else(no_selection)
    }

    /// Whether `action` is neither left out of `row` nor disabled on it, nor is the check box's action it unchecks.
    pub(crate) fn allows(&self, row: &R, action: &str) -> bool {
        let allowed = self.actions_of(row);
        let checks = action.strip_suffix(template::UNCHECKED_SUFFIX);
        allowed.allows(action) && checks.is_none_or(|checks| allowed.allows(checks))
    }

    /// What `action` asks before it runs: its own question, or that of the check box's action it unchecks.
    fn confirmation_of(&self, action: &str) -> Option<&Confirmation<R>> {
        let of = |name: &str| self.confirmations.iter().find(|(own, _)| own == name);
        of(action)
            .or_else(|| action.strip_suffix(template::UNCHECKED_SUFFIX).and_then(of))
            .map(|(_, confirmation)| confirmation)
    }

    /// The actions left out of `row` and disabled on it.
    fn actions_of(&self, row: &R) -> RowActions {
        let actions = self
            .row_actions
            .as_ref()
            .map(|actions| actions(row))
            .unwrap_or_default();
        match &self.withheld {
            Some(withheld) => withheld(row, actions),
            None => actions,
        }
    }

    /// The same table, whose actions of a row are those `withheld` makes of its [`row_actions`](Self::row_actions): a
    /// component's own, which that then leaves alone.
    pub(crate) fn withhold(mut self, withheld: impl Fn(&R, RowActions) -> RowActions + Send + Sync + 'static) -> Self {
        self.withheld = Some(Box::new(withheld));
        self
    }
}

fn missing_state() -> Error {
    Error::new(ErrorKind::Internal, "the lens of the table's state points at nothing")
}

/// What the arrangement of the columns needs of `column`, whose id is `id`.
fn facts_of<'a, R>(id: &'a str, column: &Column<R>) -> Facts<'a> {
    Facts {
        id,
        hideable: column.is_hideable(),
        hidden: column.is_hidden(),
        movable: column.is_movable(),
    }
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

impl<S: Send + 'static, R, C> AntiliaTable<S, R, String, C> {
    /// The same table, with a search in its navigation, before its paging, as the CRUD panel's in its
    /// [navigation](crate::crud::Crud::in_navigation) (#542): the text typed, trimmed, becomes the table's filter, and
    /// the table shows its first page of the rows it keeps. A text longer than `max_chars` characters is refused on the
    /// server, and leaves the filter as it was.
    pub fn search(self, max_chars: usize) -> Self {
        self.search_with(max_chars, SearchLook::new())
    }

    /// The same table, with a search in its navigation as [`search`](Self::search) has it, its label, placeholder and
    /// button as `look` has them (#797).
    pub fn search_with(mut self, max_chars: usize, look: SearchLook) -> Self {
        let state = Arc::clone(&self.state);
        let filter = Searched(Arc::clone(&self.state));
        self.search_after_actions = look.is_after_actions();
        self.search = Some(Box::new(crud::navigation_search(
            filter,
            max_chars,
            look,
            move |page: &mut S, cx: &mut EventContext<'_>, table: &ComponentPath| {
                if let Some(kept) = state.get_mut(page) {
                    kept.table_mut().set_page(0);
                }
                if cx.is_ajax() {
                    reload(cx, table.as_str());
                }
            },
        )));
        self
    }
}

/// The filter of a table's state, as its search shows and writes it: written whole, it shows the first page of the
/// rows it keeps.
struct Searched<S>(Arc<dyn Lens<S, Target = Kept<String>>>);

impl<S> Lens<S> for Searched<S> {
    type Target = String;

    fn get<'s>(&self, state: &'s S) -> Option<&'s String> {
        self.0.get(state).map(|kept| kept.table().filter())
    }

    /// Nothing: the filter is only [`set`](Self::set).
    fn get_mut<'s>(&self, _state: &'s mut S) -> Option<&'s mut String> {
        None
    }

    fn set(&self, state: &mut S, value: String) -> bool {
        match self.0.get_mut(state) {
            Some(kept) => {
                kept.table_mut().set_filter(value);
                true
            }
            None => false,
        }
    }
}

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

impl<S, R, F, C> WithChildren for AntiliaTable<S, R, F, C> {
    type Children = C;
}

/// What a row of a table tells its templates' actions: those left out of it and disabled on it, with their reasons in
/// the page's language, and the URLs of its links.
struct RowShown<'a, 'r> {
    actions: &'a RowActions,
    reasons: &'a [String],
    key: &'a str,
    cx: Option<&'a RenderContext<'r>>,
    /// The table's path, which the links send their events to.
    table: &'a ComponentPath,
    values: &'a serde_json::Value,
}

impl RowActionsOf for RowShown<'_, '_> {
    fn hidden(&self, action: &str) -> bool {
        self.actions.hidden.iter().any(|hidden| hidden == action)
    }

    fn disabled(&self, action: &str) -> Option<&str> {
        self.actions
            .disabled
            .iter()
            .position(|(disabled, _)| disabled == action)
            .map(|at| self.reasons[at].as_str())
    }

    fn link(&self, action: &str) -> Option<String> {
        self.cx
            .map(|cx| cx.link_url_at(self.table, &link_event(action, Some(self.key))))
    }

    fn checked(&self, path: &str) -> bool {
        template::lookup(self.values, path) == Some(&serde_json::Value::Bool(true))
    }
}

impl<S, R, F, C> AntiliaTable<S, R, F, C>
where
    S: Send + Sync,
    R: Keyed + Serialize + Clone + Send + Sync,
    F: 'static,
    C: EachChild<Column<R>> + Send + Sync,
{
    /// Renders the table, with what `extras` adds to it.
    pub(crate) fn render_with(
        &self,
        markup: &Markup,
        state: &S,
        extras: Option<&Extras<'_, S>>,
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
        let data = (self.rows)(state);
        let session = cx.page_context().and_then(|page| page.session_key());
        let columns = self.columns_state(kept, session.as_ref());
        let after = extras.and_then(|extras| extras.after);
        let cells = self.cells(markup, extras, cx)?;
        self.check_confirmations(markup)?;
        self.check_row_actions(markup, &cells, data)?;
        self.warn_of_unknown_columns(markup, &cells, after);
        let cells = self.arrange(cells, columns.as_ref(), after);
        let layout = self.layout(&cells, columns, cx)?;
        let look = self.look.get(state, cx);
        self.look.mark(state, cx);
        cx.append_attribute("class", &look.classes(&[Part::TABLE]), " ");
        if let Some(extras) = extras {
            cx.append_attribute("class", extras.class, " ");
        }
        cx.set_attribute(TABLE_ATTRIBUTE, "");
        if self.navigating.veil {
            cx.set_attribute(VEIL_ATTRIBUTE, "");
        }
        if layout.fill {
            cx.set_attribute("data-dt-fill", "");
        }
        if let Some(json) = &self.json {
            if json.lazy {
                cx.set_attribute("aria-busy", "true");
            }
            let selected = look.classes(&[Part::TABLE_ROW_SELECTED]);
            if !selected.trim().is_empty() && selected.trim() != "selected" {
                cx.set_attribute("data-dt-selected-class", selected.trim());
            }
        }
        if let Some(resizing) = self.arranging.resizing {
            cx.append_attribute("class", "antilia-resizable-columns", " ");
            cx.set_attribute("data-dt-resize", resizing.name());
            let least = self.arranging.min_width.unwrap_or(MIN_WIDTH).min(9999);
            cx.set_attribute("data-dt-min-width", &least.to_string());
        }
        if cx.is_enabled() {
            let url = cx.event_url(ACTION_EVENT);
            cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{ACTION_EVENT}"), &url);
        }
        if let Some(token) = self.pushed.as_ref().and_then(|topic| cx.push_token(topic)) {
            cx.append_attribute(PUSH_ATTRIBUTE, &token, " ");
            if cx.is_enabled() {
                let url = cx.event_url(PUSH_EVENT);
                cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{PUSH_EVENT}"), &url);
            }
        }
        // The table's element first, which an Ajax update finds by its id, then its content and the children in it.
        cx.open_tag(markup);
        self.content(&id, &cells, data, kept, extras, &look, &layout, state, cx)?;
        cx.close_tag(markup);
        Ok(())
    }

    /// The columns as the user arranged them: those the table's state keeps, else those its store keeps for the
    /// session `session`.
    fn columns_state(&self, kept: &Kept<F>, session: Option<&bails::SessionKey>) -> Option<ColumnsState> {
        match kept.selection().and_then(TableState::columns) {
            Some(columns) => Some(columns.clone()),
            None => self.arranging.kept.as_ref().and_then(|kept| kept.load(session)),
        }
    }

    /// What the arrangement needs of each of the table's columns, with its id, in the order of its HTML.
    fn facts(&self) -> Vec<Facts<'_>> {
        let mut facts = Vec::new();
        self.columns
            .each_child(&mut |id, column: &Column<R>| facts.push(facts_of(id, column)));
        facts
    }

    /// Fails for a question about an action the table does not handle: it is never asked, and the action meant runs
    /// without it.
    fn check_confirmations(&self, markup: &Markup) -> Result<()> {
        let unknown = self
            .confirmations
            .iter()
            .find(|(action, _)| !self.actions.iter().any(|(own, _)| own == action));
        match unknown {
            Some((action, _)) => Err(unknown_name(
                markup.location(),
                "confirm",
                action,
                "no `action` of the table has a handler for it",
            )),
            None => Ok(()),
        }
    }

    /// Warns of each call that names a column the table has not.
    fn warn_of_unknown_columns(&self, markup: &Markup, cells: &[Cells<'_, R>], after: Option<&str>) {
        let columns = self
            .components
            .iter()
            .map(|cells| ("component_cells", cells.column.as_ref()));
        for (call, column) in columns.chain(after.map(|after| ("actions_after", after))) {
            if !cells
                .iter()
                .any(|cells| cells.header.is_some_and(|(own, _)| own.id() == column))
            {
                warn_unknown(markup.location(), call, column, "the table's HTML has no such column");
            }
        }
    }

    /// Fails for an action left out of a row of `data` or disabled on it that the table neither handles nor shows in
    /// `cells`, its columns, hidden ones too: the one meant is still allowed on the row.
    fn check_row_actions(&self, markup: &Markup, cells: &[Cells<'_, R>], data: &TableData<R>) -> Result<()> {
        let Some(of) = &self.row_actions else {
            return Ok(());
        };
        data.rows()
            .iter()
            .try_for_each(|row| self.check_row_actions_of(markup, cells, &of(row)))
    }

    fn check_row_actions_of(&self, markup: &Markup, cells: &[Cells<'_, R>], actions: &RowActions) -> Result<()> {
        let hidden = actions.hidden.iter().map(|action| ("hide", action));
        let disabled = actions.disabled.iter().map(|(action, _)| ("disable", action));
        for (call, action) in hidden.chain(disabled) {
            if !self.actions.iter().any(|(own, _)| own == action)
                && !cells
                    .iter()
                    .any(|cells| cells.template.actions().contains(&action.as_str()))
            {
                return Err(unknown_name(
                    markup.location(),
                    call,
                    action,
                    "the table has no such action",
                ));
            }
        }
        Ok(())
    }

    /// The columns of the table's HTML, `cells`, shown and in the order `columns` gives them, and the one a component
    /// adds after the column `after`, or last.
    fn arrange<'m>(
        &self,
        cells: Vec<Cells<'m, R>>,
        columns: Option<&ColumnsState>,
        after: Option<&str>,
    ) -> Vec<Cells<'m, R>> {
        let (own, extra): (Vec<_>, Vec<_>) = cells.into_iter().partition(|cells| cells.header.is_some());
        let facts: Vec<Facts<'m>> = own
            .iter()
            .filter_map(|cells| cells.header.map(|(markup, column)| facts_of(markup.id(), column)))
            .collect();
        let shown = columns::shown(&facts, columns);
        let mut slots: Vec<Option<Cells<'m, R>>> = own.into_iter().map(Some).collect();
        let mut arranged: Vec<Cells<'m, R>> = shown.iter().filter_map(|index| slots[*index].take()).collect();
        let place = after.map_or(arranged.len(), |after| {
            arranged
                .iter()
                .position(|cells| cells.header.is_some_and(|(markup, _)| markup.id() == after))
                .map_or(0, |place| place + 1)
        });
        arranged.splice(place..place, extra);
        arranged
    }

    /// How the table lays out `cells`, the columns it shows, arranged as `columns` says.
    fn layout(&self, cells: &[Cells<'_, R>], columns: Option<ColumnsState>, cx: &RenderContext<'_>) -> Result<Layout> {
        let mut ids: Vec<&str> = Vec::with_capacity(cells.len() + 1);
        let mut shares = Vec::with_capacity(cells.len() + 1);
        if self.selection != Selection::None {
            ids.push(SELECTION_COLUMN);
            shares.push(SELECTION_SHARE);
        }
        let mut shared = false;
        for cells in cells {
            match cells.header {
                Some((markup, column)) => {
                    ids.push(markup.id());
                    shared |= column.share().is_some();
                    shares.push(column.share().unwrap_or(1.0));
                }
                None => {
                    ids.push(EXTRAS_COLUMN);
                    let (each, least) = EXTRAS_SHARE;
                    shares.push((each * f64::from(buttons(&cells.source))).max(least));
                }
            }
        }
        let extras_keep = extras_keep(cells);
        let extras = cells
            .iter()
            .find(|cells| cells.header.is_none() && extras_keep)
            .map_or(0, |cells| extras_least(&cells.source));
        let least = |id: &str| {
            if id == EXTRAS_COLUMN {
                return extras;
            }
            self.column(id).and_then(Column::least_width).unwrap_or(0)
        };
        let resized: Option<Vec<u32>> = self.arranging.resizing.and(columns.as_ref()).and_then(|columns| {
            let kept: Vec<Option<u32>> = ids.iter().map(|id| columns.widths.get(*id).copied()).collect();
            kept.iter().any(Option::is_some).then(|| {
                let missing = self.missing_width(&ids, &kept);
                ids.iter()
                    .zip(&kept)
                    .map(|(id, width)| width.unwrap_or_else(|| missing(id)).max(least(id)))
                    .collect()
            })
        });
        let percent = |values: &[f64]| -> Vec<Option<String>> {
            let total: f64 = values.iter().sum();
            values
                .iter()
                .map(|value| (total > 0.0).then(|| format!("{:.4}%", value / total * 100.0)))
                .collect()
        };
        let fill = self.arranging.fill;
        let pixels = resized.is_some();
        let (mut widths, fill) = match resized {
            Some(pixels) if fill && self.arranging.resizing == Some(Resizing::Fit) => (
                percent(&pixels.iter().map(|pixels| f64::from(*pixels)).collect::<Vec<_>>()),
                true,
            ),
            // Stretched, a table as wide as its parent stays so, its empty last column taking what the others leave (#762).
            Some(pixels) => (
                pixels.iter().map(|pixels| Some(format!("{pixels}px"))).collect(),
                fill && self.has_filler(cells),
            ),
            None if shared => (percent(&shares), fill),
            None => (vec![None; ids.len()], fill),
        };
        let sized = widths.iter().any(Option::is_some);
        if self.has_filler(cells) {
            let stretched = pixels && self.arranging.resizing == Some(Resizing::Stretch);
            widths.push(match (stretched, pixels && !fill) {
                (true, false) => None,
                (_, true) => Some(FILLER_PIXELS.to_owned()),
                (false, false) => Some(FILLER_WIDTH.to_owned()),
            });
        }
        let mut chooser = Vec::new();
        if self.arranging.chooser {
            let facts = self.facts();
            let order = columns::ordered(&facts, columns.as_ref());
            let all_hidden = columns::shown(&facts, columns.as_ref()).len() == facts.len()
                && facts.iter().any(|facts| columns::is_hidden(facts, columns.as_ref()));
            for index in order {
                let facts = &facts[index];
                if let Some(column) = facts.hideable.then(|| self.column(facts.id)).flatten() {
                    let shown = all_hidden || !columns::is_hidden(facts, columns.as_ref());
                    chooser.push((facts.id.to_owned(), cx.text(column.header_key(facts.id))?, shown));
                }
            }
        }
        // Stretched without widths, the columns get a colgroup all the same, which the module lays out by their content
        // and an update morphs in place (#797).
        let by_content = !sized && self.arranging.resizing == Some(Resizing::Stretch);
        if by_content {
            widths.iter_mut().for_each(|width| *width = None);
        }
        Ok(Layout {
            widths: (sized || by_content).then_some(widths),
            fill,
            chooser,
        })
    }

    /// The width of a column shown, of `ids`, that has none of the widths `kept` since the user resized the others (a
    /// column shown again, say): the mean of the columns of rows that have one, the narrowest a column is resized to
    /// for the selection's and the component's own columns.
    fn missing_width(&self, ids: &[&str], kept: &[Option<u32>]) -> impl Fn(&str) -> u32 {
        let least = u32::from(self.arranging.min_width.unwrap_or(MIN_WIDTH));
        let own: Vec<u32> = ids
            .iter()
            .zip(kept)
            .filter(|(id, _)| **id != SELECTION_COLUMN && **id != EXTRAS_COLUMN)
            .filter_map(|(_, width)| *width)
            .collect();
        let count = u32::try_from(own.len()).unwrap_or(u32::MAX);
        let mean = own.iter().sum::<u32>().checked_div(count).unwrap_or(least);
        move |id: &str| {
            if id == SELECTION_COLUMN || id == EXTRAS_COLUMN {
                least
            } else {
                mean.max(least)
            }
        }
    }

    /// The columns as the user arranged them before the event: those of the table's state, else those of its store
    /// for the session of `cx`, else as they are at first.
    fn arranged(&self, state: &S, cx: &EventContext<'_>) -> Result<ColumnsState> {
        let session = cx.page_context().session_key();
        Ok(self
            .columns_state(self.table(state)?, session.as_ref())
            .unwrap_or_default())
    }

    /// Keeps `columns` in the table's state and in its store, for the session of `cx`.
    fn keep(&self, columns: ColumnsState, state: &mut S, cx: &EventContext<'_>) -> Result<()> {
        let columns = columns.checked();
        if let Some(kept) = &self.arranging.kept {
            kept.save(cx.page_context().session_key().as_ref(), &columns);
        }
        self.selection_mut(state)?.set_columns(Some(columns));
        Ok(())
    }

    /// Keeps what `change` changes of what the user chose in the table's store, when it has one, and in its state.
    fn remember(&self, change: impl FnOnce(&mut ColumnsState), state: &mut S, cx: &EventContext<'_>) -> Result<()> {
        let Some(kept) = &self.arranging.kept else {
            return Ok(());
        };
        let mut columns = self.arranged(state, cx)?;
        change(&mut columns);
        let columns = columns.checked();
        kept.save(cx.page_context().session_key().as_ref(), &columns);
        if let Some(table) = self.table_mut(state)?.selection_mut() {
            table.set_columns(Some(columns));
        }
        Ok(())
    }

    /// Shows the columns that may be hidden whose ids `value` names, separated by commas, and hides the others; one
    /// column at least stays shown.
    fn show_columns(&self, value: Option<&str>, state: &mut S, cx: &EventContext<'_>) -> Result<()> {
        let chosen: Vec<&str> = value
            .unwrap_or_default()
            .split(',')
            .filter(|id| !id.is_empty())
            .collect();
        let facts = self.facts();
        let hidden: Vec<String> = facts
            .iter()
            .filter(|facts| facts.hideable && !chosen.contains(&facts.id))
            .map(|facts| facts.id.to_owned())
            .collect();
        if hidden.len() == facts.len() {
            return Err(Error::new(
                ErrorKind::BadRequest,
                "the column chooser hides every column",
            ));
        }
        let mut columns = self.arranged(state, cx)?;
        columns.hidden = Some(hidden);
        self.keep(columns, state, cx)
    }

    /// Moves a column shown as `value`, `<from>,<to>`, says, when it moves a movable column and leaves the others in
    /// their places.
    fn move_column(&self, value: Option<&str>, state: &mut S, cx: &EventContext<'_>) -> Result<()> {
        let refused = || Error::new(ErrorKind::BadRequest, "the table moves no column so");
        let mut columns = self.arranged(state, cx)?;
        if !self.arranging.moving {
            return Err(refused());
        }
        columns.order = value
            .and_then(|value| columns::moved(&self.facts(), &columns, value, |facts| facts.movable))
            .ok_or_else(refused)?;
        self.keep(columns, state, cx)
    }

    /// Keeps the widths of the columns shown as `value`, `<id>:<pixels>,…`, says.
    fn resize_columns(&self, value: Option<&str>, state: &mut S, cx: &EventContext<'_>) -> Result<()> {
        let refused = || Error::new(ErrorKind::BadRequest, "the table has no such widths of columns");
        if self.arranging.resizing.is_none() {
            return Err(refused());
        }
        let facts = self.facts();
        let mut columns = self.arranged(state, cx)?;
        for pair in value.unwrap_or_default().split(',').filter(|pair| !pair.is_empty()) {
            let (id, pixels) = pair.split_once(':').ok_or_else(refused)?;
            let known = id == SELECTION_COLUMN || id == EXTRAS_COLUMN || facts.iter().any(|facts| facts.id == id);
            let pixels = pixels
                .parse::<f64>()
                .ok()
                .filter(|pixels| pixels.is_finite())
                .map(f64::round)
                .filter(|pixels| (1.0..=f64::from(MOST_WIDTH)).contains(pixels))
                .ok_or_else(refused)?;
            if !known {
                return Err(refused());
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            columns.widths.insert(id.to_owned(), pixels as u32);
        }
        self.keep(columns, state, cx)
    }

    /// Handles the action `action` of the row with `key`, or of none: see the [module](self).
    async fn act(
        &self,
        action: &str,
        key: Option<&str>,
        value: Option<&str>,
        state: &mut S,
        cx: &mut EventContext<'_>,
    ) -> Result<()> {
        cx.keep_page();
        if action == RECOUNT_ACTION && self.json.is_some() {
            cx.add_self();
            return Ok(());
        }
        let mut asked = None;
        if let Some(kept) = self.table_mut(state)?.selection_mut() {
            kept.set_order(Vec::new());
            asked = kept.take_asking();
        }
        let path = cx.path().as_str().to_owned();
        let infinite = (self.rows)(state).is_infinite();
        match action {
            CONFIRM_ACTION => {
                cx.add_self();
                if let Some((action, key)) = asked {
                    match self.runnable(&action, &key, state) {
                        Ok((handler, row)) => handler(state, &row, cx),
                        Err(row) => self.not_found(&action, &key, row.as_ref(), state, cx),
                    }
                }
            }
            CANCEL_ACTION => cx.add_self(),
            SELECT_ACTION | DESELECT_ACTION => {
                let key = key.ok_or_else(|| no_key(action))?;
                self.select_row(action == SELECT_ACTION, key, state)?;
                self.selection_changed(state, cx);
                cx.add_self();
            }
            SELECT_PAGE_ACTION | DESELECT_PAGE_ACTION => {
                self.select_page(action == SELECT_PAGE_ACTION, state)?;
                self.selection_changed(state, cx);
                cx.add_self();
            }
            SELECT_ALL_ACTION => {
                if self.selection == Selection::Many {
                    self.selection_mut(state)?.select_all();
                    self.selection_changed(state, cx);
                }
                cx.add_self();
            }
            CLEAR_SELECTION_ACTION => {
                if self.selection != Selection::None {
                    self.selection_mut(state)?.clear_selection();
                    self.selection_changed(state, cx);
                }
                cx.add_self();
            }
            FIRST_PAGE_ACTION | PREVIOUS_PAGE_ACTION | NEXT_PAGE_ACTION | LAST_PAGE_ACTION if !infinite => {
                self.turn(action, state)?;
                self.turned(state, cx)?;
                self.tell(&self.navigating.on_navigation, state, cx);
                self.keeps_rows(cx);
                reload(cx, &path);
            }
            _ if !infinite && action.starts_with(PAGE_ACTION_PREFIX) => {
                let page = action[PAGE_ACTION_PREFIX.len()..]
                    .parse::<u64>()
                    .map_err(|_| Error::new(ErrorKind::BadRequest, format!("`{action}` names no page")))?;
                let data = (self.rows)(state);
                let page = page.min(last_page(data.count(), data.per_page()));
                self.table_mut(state)?.table_mut().set_page(page);
                self.turned(state, cx)?;
                self.tell(&self.navigating.on_navigation, state, cx);
                self.keeps_rows(cx);
                reload(cx, &path);
            }
            ROWS_PER_PAGE_ACTION if !infinite => {
                let rows = value
                    .and_then(|value| value.parse::<u64>().ok())
                    .filter(|rows| self.offers(*rows))
                    .ok_or_else(|| {
                        Error::new(ErrorKind::BadRequest, "the table offers no such number of rows a page")
                    })?;
                let first = (self.rows)(state).first();
                let table = self.table_mut(state)?.selection_mut().ok_or_else(|| {
                    Error::new(
                        ErrorKind::Internal,
                        "the table's rows a page may be chosen, but it keeps its state in the core's \
                         `bails::table::TableState`, which keeps no choice: keep it in a \
                         `antilia_widgets::table::TableState`",
                    )
                })?;
                table.set_per_page(rows);
                table.set_page(first / rows.max(1));
                self.remember(|columns| columns.rows_per_page = Some(rows), state, cx)?;
                self.turned(state, cx)?;
                self.tell(&self.navigating.on_navigation, state, cx);
                self.keeps_rows(cx);
                reload(cx, &path);
            }
            MORE_ACTION if infinite => {
                let data = (self.rows)(state);
                if data.has_more() {
                    let page = data.page().saturating_add(1);
                    self.table_mut(state)?.table_mut().set_page(page);
                }
                cx.add_self();
            }
            _ if action.starts_with(SORT_ACTION_PREFIX) => {
                self.sort(&action[SORT_ACTION_PREFIX.len()..], state)?;
                let sort = self.table(state)?.table().sort().cloned();
                self.remember(|columns| columns.sort = sort, state, cx)?;
                self.deselect_all(state, cx)?;
                self.tell(&self.navigating.on_navigation, state, cx);
                cx.add_self();
            }
            SHOW_COLUMNS_ACTION if self.arranging.chooser => {
                self.show_columns(value, state, cx)?;
                self.tell(&self.navigating.on_columns, state, cx);
                cx.add_self();
            }
            MOVE_COLUMN_ACTION => {
                self.move_column(value, state, cx)?;
                self.tell(&self.navigating.on_columns, state, cx);
                cx.add_self();
            }
            RESIZE_COLUMNS_ACTION => {
                self.resize_columns(value, state, cx)?;
                self.tell(&self.navigating.on_columns_resized, state, cx);
            }
            _ if key.is_none() && self.exports.iter().any(|export| export.format.action() == action) => {
                let export = self.exports.iter().find(|export| export.format.action() == action);
                if let Some(export) = export {
                    cx.download(Download::resource(path, export.format.resource()))?;
                }
            }
            _ if action.starts_with(RESERVED_ACTION_PREFIX) => {
                return Err(Error::new(
                    ErrorKind::NotFound,
                    format!("the table has no action `{action}`"),
                ));
            }
            _ if key.is_none() && self.navigating.toolbar.iter().any(|(own, _)| own.name() == action) => {
                if let Some((_, handler)) = self.navigating.toolbar.iter().find(|(own, _)| own.name() == action) {
                    handler(state, cx).await;
                }
            }
            _ => {
                let Some(key) = key else {
                    return Err(if self.actions.iter().any(|(own, _)| own == action) {
                        no_key(action)
                    } else {
                        Error::new(ErrorKind::NotFound, format!("the table has no action `{action}`"))
                    });
                };
                match self.runnable(action, key, state) {
                    Ok(_) if self.confirmation_of(action).is_some() => {
                        let table = self.table_mut(state)?.selection_mut().ok_or_else(no_selection)?;
                        table.ask(action, key);
                        cx.add_self();
                    }
                    Ok((handler, row)) => handler(state, &row, cx),
                    Err(_) if action.len().max(key.len()) > MOST_NOT_FOUND => {
                        return Err(Error::new(
                            ErrorKind::BadRequest,
                            "the action or the key of the table's event is longer than any it offers",
                        ));
                    }
                    Err(row) => {
                        cx.add_self();
                        self.not_found(action, key, row.as_ref(), state, cx);
                    }
                }
            }
        }
        Ok(())
    }

    /// The handler of `action` and the row with `key` it runs on, or else the row, if the page shows it.
    fn runnable(&self, action: &str, key: &str, state: &S) -> std::result::Result<(&ActionHandler<S, R>, R), Option<R>>
    where
        R: Keyed + Clone,
    {
        let row = (self.rows)(state).find(key).cloned();
        match (self.actions.iter().find(|(own, _)| own == action), row) {
            (Some((_, handler)), Some(row)) if self.allows(&row, action) => Ok((handler.as_ref(), row)),
            (_, row) => Err(row),
        }
    }

    /// Tells the page's handler of a row's action that cannot run.
    fn not_found(&self, action: &str, key: &str, row: Option<&R>, state: &mut S, cx: &mut EventContext<'_>) {
        if let Some(handler) = &self.not_found {
            handler(state, action, key, row, cx);
        }
    }

    /// Selects the row with `key`, or leaves it unselected. A row the page does not show is not selected.
    fn select_row(&self, select: bool, key: &str, state: &mut S) -> Result<()> {
        if self.selection == Selection::None {
            return Ok(());
        }
        if !select {
            let shown = self.shown_keys(state);
            let table = self.selection_mut(state)?;
            table.keep_shown(shown);
            table.deselect(&key);
            return Ok(());
        }
        let Some(key) = (self.rows)(state).find(key).map(Keyed::key) else {
            return Ok(());
        };
        let table = self.selection_mut(state)?;
        if self.selection == Selection::One {
            table.clear_selection();
        }
        table.select(&key);
        Ok(())
    }

    /// Selects the rows shown, or leaves them unselected.
    fn select_page(&self, select: bool, state: &mut S) -> Result<()> {
        if self.selection != Selection::Many {
            return Ok(());
        }
        let keys: Vec<R::Key> = (self.rows)(state).rows().iter().map(Keyed::key).collect();
        let shown = self.shown_keys(state);
        let table = self.selection_mut(state)?;
        if !select {
            table.keep_shown(shown);
        }
        for key in &keys {
            if select {
                table.select(key);
            } else {
                table.deselect(key);
            }
        }
        Ok(())
    }

    /// The keys of the rows shown, as the browser shows them.
    /// Answers a push that fired the table's topic (#413): renders again for the rows it shows.
    fn pushed(&self, event: &Event, topic: &Topic, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        cx.keep_page();
        let Some(push) = RowsPush::of(event, topic)? else {
            return Err(Error::new(
                ErrorKind::NotFound,
                format!("the table at `{}` takes no pushes to another topic", cx.path()),
            ));
        };
        if self.json.is_some() {
            return self.pushed_json(push, state, cx);
        }
        let shown = self.shown_keys(state);
        let again = match push {
            RowsPush::Changed(keys) => keys.iter().any(|key| shown.contains(key)),
            RowsPush::Order(keys) => {
                let mut named = keys.clone();
                named.sort_unstable();
                named.dedup();
                let mut own = shown.clone();
                own.sort_unstable();
                let same = named.len() == keys.len() && named == own;
                if same && let Some(kept) = self.table_mut(state)?.selection_mut() {
                    kept.set_order(keys);
                }
                same
            }
            RowsPush::Refresh => true,
        };
        if again {
            cx.add_self();
        }
        Ok(())
    }

    /// Answers a push to a table of JSON rows (#660) with calls of its module, instead of rendering it again: each row
    /// shown that changed, again; the rows shown in the order the push gives, inline; and, for a refresh, the rows the
    /// module fetches again. Rows longer than the module takes in a call are fetched again too.
    fn pushed_json(&self, push: RowsPush, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let id = markup_id(cx.path().as_str());
        match push {
            RowsPush::Changed(keys) => {
                let keys: HashSet<String> = keys.into_iter().collect();
                let data = (self.rows)(state);
                let rows = self.json_entries(
                    data,
                    |row| keys.contains(&row.key().to_string()),
                    self.table(state)?,
                    &|key| cx.text(key),
                )?;
                if rows.is_empty() {
                    return Ok(());
                }
                if json::fits(&rows) {
                    for row in rows {
                        cx.call(ROWS_CALL, vec![json::rows_call(&id, Some(("row", row)))]);
                    }
                } else {
                    cx.call(ROWS_CALL, vec![json::rows_call(&id, None)]);
                }
            }
            RowsPush::Order(keys) => {
                let mut named = keys.clone();
                named.sort_unstable();
                named.dedup();
                let mut own = self.shown_keys(state);
                own.sort_unstable();
                if named.len() != keys.len() || named != own {
                    return Ok(());
                }
                if let Some(kept) = self.table_mut(state)?.selection_mut() {
                    kept.set_order(keys);
                }
                let data = (self.rows)(state);
                let rows = self.json_entries(data, |_| true, self.table(state)?, &|key| cx.text(key))?;
                let answer = self.json_page(data.count(), data, rows);
                cx.call(ROWS_CALL, vec![json::rows_call(&id, Some(("answer", answer)))]);
            }
            RowsPush::Refresh => cx.call(ROWS_CALL, vec![json::rows_call(&id, None)]),
        }
        Ok(())
    }

    /// The rows of `data` that `chosen` takes, as the module takes them, numbered as they are shown, in the order a push
    /// gave them.
    fn json_entries(
        &self,
        data: &TableData<R>,
        chosen: impl Fn(&R) -> bool,
        kept: &Kept<F>,
        text: &dyn Fn(&str) -> Result<String>,
    ) -> Result<Vec<Value>> {
        let order = kept.selection().map_or(&[][..], TableState::order);
        let mut rows = Vec::new();
        for (index, row) in ordered(data.rows(), order).into_iter().enumerate() {
            if chosen(row) {
                let number = data
                    .first()
                    .saturating_add(u64::try_from(index).unwrap_or(u64::MAX))
                    .saturating_add(1);
                let selected = kept.selection().is_some_and(|kept| kept.is_selected(&row.key()));
                rows.push(self.entry(row, number, selected, text)?.to_json());
            }
        }
        Ok(rows)
    }

    /// The answer of a page of JSON rows, `rows`, the page of `data`, of `count` the filter keeps.
    fn json_page(&self, count: u64, data: &TableData<R>, rows: Vec<Value>) -> Value {
        let listed = self.json.as_ref().map_or(count, |json| json.listed(count));
        let page = if data.is_infinite() { 0 } else { data.page() };
        json!({ "rows": rows, "itemCount": listed, "currentPage": page })
    }

    /// Answers the recount an infinite table of JSON rows gets from its module once it loaded more of them, or found
    /// they count otherwise (#660): the table's state shows as many pages as the module's `shown` rows fill, and the
    /// table renders again only when it would show other rows than the module, or end otherwise.
    fn recounted(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        cx.keep_page();
        let form = event.form();
        let Some(shown) = form.get(json::SHOWN_FIELD) else {
            cx.add_self();
            return Ok(());
        };
        let shown = Some(shown)
            .filter(|shown| (1..=15).contains(&shown.len()) && shown.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|shown| shown.parse::<u64>().ok())
            .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the rows the table shows are no count"))?;
        let more = form.get(json::MORE_FIELD) == Some("1");
        let data = (self.rows)(state);
        let per_page = data.per_page().max(1);
        let listed = self
            .json
            .as_ref()
            .map_or(data.count(), |json| json.listed(data.count()));
        let pages = shown.div_ceil(per_page).max(1);
        let length = pages.saturating_mul(per_page);
        self.table_mut(state)?.table_mut().set_page(pages - 1);
        if shown != length.min(listed) || more != (length < listed) {
            cx.add_self();
        }
        Ok(())
    }

    /// Gives a table of JSON rows what a handler gave it (#660): a row again, or the rows of its page inline. A table
    /// of other rows renders again.
    fn given_again(&self, again: &RowsAgain<R>, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        if self.json.is_none() {
            cx.add_self();
            return Ok(());
        }
        let id = markup_id(cx.path().as_str());
        let data = (self.rows)(state);
        let kept = self.table(state)?;
        let call = match again {
            RowsAgain::Row(row) => {
                let key = row.key().to_string();
                let order = kept.selection().map_or(&[][..], TableState::order);
                let at = ordered(data.rows(), order)
                    .iter()
                    .position(|shown| shown.key().to_string() == key);
                let number = at.map_or(1, |at| {
                    data.first()
                        .saturating_add(u64::try_from(at).unwrap_or(u64::MAX))
                        .saturating_add(1)
                });
                let selected = kept.selection().is_some_and(|kept| kept.is_selected(&row.key()));
                let mut entry = self.entry(row, number, selected, &|key| cx.text(key))?.to_json();
                if at.is_none()
                    && let Some(entry) = entry.as_object_mut()
                {
                    entry.remove("number");
                }
                json::rows_call(&id, Some(("row", entry)))
            }
            RowsAgain::Rows(rows, count) => {
                if u64::try_from(rows.len()).unwrap_or(u64::MAX) > MOST_ROWS_ASKED {
                    json::rows_call(&id, None)
                } else {
                    let mut entries = Vec::with_capacity(rows.len());
                    for (index, row) in rows.iter().enumerate() {
                        let number = data
                            .first()
                            .saturating_add(u64::try_from(index).unwrap_or(u64::MAX))
                            .saturating_add(1);
                        let selected = kept.selection().is_some_and(|kept| kept.is_selected(&row.key()));
                        entries.push(self.entry(row, number, selected, &|key| cx.text(key))?.to_json());
                    }
                    json::rows_call(&id, Some(("answer", self.json_page(*count, data, entries))))
                }
            }
        };
        cx.call(ROWS_CALL, vec![call]);
        Ok(())
    }

    fn shown_keys(&self, state: &S) -> Vec<String> {
        (self.rows)(state)
            .rows()
            .iter()
            .map(|row| row.key().to_string())
            .collect()
    }

    /// Tells the handler of the selection that it changed.
    fn selection_changed(&self, state: &mut S, cx: &mut EventContext<'_>) {
        self.tell(&self.navigating.on_selection, state, cx);
    }

    fn tell(&self, handler: &Option<Box<TableHandler<S>>>, state: &mut S, cx: &mut EventContext<'_>) {
        if let Some(handler) = handler {
            handler(state, cx);
        }
    }

    /// Clears the selection once the table shows another page, when it is told to.
    fn turned(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        if self.navigating.clear_on_turn {
            self.deselect_all(state, cx)?;
        }
        Ok(())
    }

    /// Says that the page turned changes no rows, so they are counted once (#1822), unless a handler of the
    /// application's ran, which may have changed them.
    fn keeps_rows(&self, cx: &EventContext<'_>) {
        let told = self.navigating.clear_on_turn && self.navigating.on_selection.is_some();
        if self.navigating.on_navigation.is_none() && !told {
            cx.page_context().rows_unchanged();
        }
    }

    /// Clears the selection and tells its handler, if a row is selected.
    fn deselect_all(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        if self.selection == Selection::None {
            return Ok(());
        }
        let Some(table) = self.table_mut(state)?.selection_mut() else {
            return Ok(());
        };
        if table.selected().is_empty() && !table.is_all_selected() {
            return Ok(());
        }
        table.clear_selection();
        self.selection_changed(state, cx);
        Ok(())
    }

    /// Shows the page `action` asks for, among the pages the rows the filter keeps fill.
    fn turn(&self, action: &str, state: &mut S) -> Result<()> {
        let data = (self.rows)(state);
        let last = last_page(data.count(), data.per_page());
        let page = data.page();
        let page = match action {
            FIRST_PAGE_ACTION => 0,
            PREVIOUS_PAGE_ACTION => page.saturating_sub(1),
            NEXT_PAGE_ACTION => page.saturating_add(1).min(last),
            _ => last,
        };
        self.table_mut(state)?.table_mut().set_page(page);
        Ok(())
    }

    /// Sorts the rows by `key`, a sortable column's, up and then down, from the first page. The key comes from the
    /// browser: one that none of the table's columns sorts by is refused, and reaches neither the state nor the
    /// provider (#151).
    fn sort(&self, key: &str, state: &mut S) -> Result<()> {
        if !self.sorts_by(key) {
            return Err(Error::new(
                ErrorKind::NotFound,
                format!("the table has no column that sorts its rows by `{key}`"),
            ));
        }
        self.table_mut(state)?.table_mut().sort_by(key);
        Ok(())
    }

    /// The column at `id` in the table's HTML.
    pub(crate) fn column(&self, id: &str) -> Option<&Column<R>> {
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

    /// The keys the table's columns sort by.
    fn sort_keys(&self) -> Vec<&str> {
        let mut keys = Vec::new();
        self.columns.each_child(&mut |_, column| keys.extend(column.sort()));
        keys
    }

    /// The file of the export whose resource is `name` (#412): the rows the filter keeps, or those selected, in the
    /// columns shown and exported, with the footer when it holds every row.
    async fn exported(&self, name: &str, state: &S, cx: &ResourceContext<'_>, page: PageContext<'_>) -> Result<Answer> {
        let export = self
            .exports
            .iter()
            .find(|export| export.format.resource() == name)
            .ok_or_else(|| Error::new(ErrorKind::NotFound, format!("the table has no resource `{name}`")))?;
        let session = cx.session_key();
        let mut all = Vec::new();
        self.columns
            .each_child(&mut |id, column: &Column<R>| all.push((id, column)));
        let facts: Vec<Facts<'_>> = all.iter().map(|(id, column)| facts_of(id, column)).collect();
        let arranged = self.columns_state(self.table(state)?, session.as_ref());
        let columns: Vec<(&str, &Column<R>)> = columns::shown(&facts, arranged.as_ref())
            .into_iter()
            .map(|index| all[index])
            .filter(|(_, column)| column.is_exported())
            .collect();
        let headers = columns
            .iter()
            .map(|(id, column)| cx.text(column.header_key(id)))
            .collect::<Result<Vec<_>>>()?;
        let kept = self.table(state)?;
        let filter = kept.table().filter();
        let (name, caption) = (export.sheet_name(filter, &page)?, export.caption(filter, &page)?);
        let read = match self.selected_keys(kept) {
            Some(keys) => export.selected(keys, &page),
            None => {
                let table = kept.table();
                export.rows(table.filter(), self.sort_of(table), &page)
            }
        };
        let rows = read.await?;
        let data = (self.rows)(state);
        let kept = self.table(state)?;
        let selected = self.selection != Selection::None
            && kept
                .selection()
                .is_some_and(|selection| selection.selected_count(data.count()) > 0);
        let whole = !selected && data.count() <= export.most();
        let footer = data
            .footer()
            .filter(|_| export.footer() && whole)
            .map(|footer| columns.iter().map(|(_, column)| column.footer_value(footer)).collect());
        let rows = rows
            .iter()
            .map(|row| {
                let json = serde_json::to_value(row).unwrap_or(Value::Null);
                columns
                    .iter()
                    .map(|(_, column)| column.export_value(row, &json))
                    .collect()
            })
            .collect();
        let sheet = Sheet {
            name,
            caption,
            headers,
            formats: columns
                .iter()
                .map(|(_, column)| column.format().map(str::to_owned))
                .collect(),
            rows,
            footer,
        };
        Ok(Answer::bytes(export.content_type(), export.file(&sheet)?).download(export.file_name()))
    }

    /// The keys of the rows selected one by one; `None` when none are, or when every row the filter keeps is.
    fn selected_keys<'t>(&self, kept: &'t Kept<F>) -> Option<&'t [String]> {
        let selection = kept.selection().filter(|_| self.selection != Selection::None)?;
        (!selection.is_all_selected() && !selection.selected().is_empty()).then(|| selection.selected())
    }

    /// The order of the rows that `table` asks for, when one of the table's columns sorts them so; else `None`, the
    /// provider's own order. The state may keep a key that none of them has: another table's that shares the state,
    /// or one from before the table's code changed (#151).
    fn sort_of<'t>(&self, table: &'t bails::table::TableState<F>) -> Option<&'t Sort> {
        table.sort().filter(|sort| self.sorts_by(&sort.key))
    }

    /// Whether each row ends with an empty cell: while columns can be resized or moved, or the body has a height.
    fn has_filler(&self, cells: &[Cells<'_, R>]) -> bool {
        let movable = || {
            cells
                .iter()
                .filter_map(|cells| cells.header)
                .any(|(_, column)| column.is_movable())
        };
        self.arranging.resizing.is_some() || (self.arranging.moving && movable()) || self.navigating.height.is_some()
    }

    /// What the header cells of `cells`, the columns shown, carry: the handles that move the movable ones and the
    /// edges that resize them, but the last one's when the table keeps its width.
    fn tools(&self, cells: &[Cells<'_, R>], cx: &RenderContext<'_>) -> Result<Tools> {
        let mut tools = Tools {
            named: self.arranging.moving || self.arranging.resizing.is_some(),
            ..Tools::default()
        };
        let columns = || cells.iter().filter_map(|cells| cells.header);
        if self.arranging.moving {
            tools.movers = columns()
                .filter(|(_, column)| column.is_movable())
                .map(|(markup, _)| markup.id().to_owned())
                .collect();
            tools.move_label = cx.text("antilia-table-move-column")?;
        }
        if let Some(resizing) = self.arranging.resizing {
            let last = cells
                .last()
                .and_then(|cells| cells.header)
                .map(|(markup, _)| markup.id());
            tools.resizers = columns()
                .filter(|(markup, column)| {
                    column.is_resizable() && !(resizing == Resizing::Fit && Some(markup.id()) == last)
                })
                .map(|(markup, _)| markup.id().to_owned())
                .collect();
            tools.resize_label = cx.text("antilia-table-resize-column")?;
        }
        Ok(tools)
    }

    /// The columns of the table's HTML, in its order, each with its component, then the one of `extras`.
    fn cells<'m>(
        &'m self,
        markup: &'m Markup,
        extras: Option<&Extras<'_, S>>,
        cx: &RenderContext<'_>,
    ) -> Result<Vec<Cells<'m, R>>> {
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
            let source = template(child, cx)?;
            cells.push(Cells {
                header: Some((child, column)),
                template: Template::read(&source),
                source,
                css_class: element.and_then(|element| element.attribute("class")),
                footer: element.and_then(|element| element.attribute("data-footer")),
            });
        }
        if let Some(Extras {
            column: Some((class, _, template)),
            ..
        }) = extras
        {
            cells.push(Cells {
                header: None,
                template: Template::read(template),
                source: (*template).to_owned(),
                css_class: Some(*class),
                footer: None,
            });
        }
        Ok(cells)
    }

    /// Writes the content of the table's element, whose id is `id`: its navigation and its headers, its rows and its
    /// footer.
    #[allow(clippy::too_many_arguments)]
    fn content(
        &self,
        id: &str,
        cells: &[Cells<'_, R>],
        data: &TableData<R>,
        kept: &Kept<F>,
        extras: Option<&Extras<'_, S>>,
        look: &Look,
        layout: &Layout,
        state: &S,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let enabled = cx.is_enabled();
        let selectable = self.selection != Selection::None;
        let filler = self.has_filler(cells).then(|| look.classes(&[Part::TABLE_FILLER]));
        let columns = cells.len() + usize::from(selectable) + usize::from(filler.is_some());
        let width = columns.to_string();
        let selected = |row: &R| kept.selection().is_some_and(|kept| kept.is_selected(&row.key()));
        let paged = !data.is_infinite();
        let place = self.navigating.place;
        let mut prefix = extras.and_then(|extras| extras.prefix).or_else(|| {
            self.search.as_deref().map(|search| Prefix {
                id: SEARCH_SEGMENT,
                component: search,
                markup: crud::navigation_search_markup(),
                after_actions: self.search_after_actions,
            })
        });
        let asking = kept
            .selection()
            .filter(|_| enabled)
            .and_then(|kept| kept.asking())
            .and_then(|(action, key)| {
                let confirmation = self.confirmation_of(action)?;
                let row = data.find(key).filter(|row| self.allows(row, action))?;
                Some((confirmation, row))
            });
        match asking {
            Some((confirmation, row)) => confirmation.write(id, row, look, cx)?,
            None if !self.confirmations.is_empty() => confirm::write_closed(look, cx),
            None => {}
        }
        if let Some(widths) = &layout.widths {
            let out = cx.out();
            out.markup("<colgroup class=\"ant-data-table-colgroup\">");
            for width in widths {
                out.markup("<col");
                if let Some(width) = width {
                    out.attribute("data-dt-width", width);
                }
                out.markup(">");
            }
            out.markup("</colgroup>");
        }
        cx.out().markup("<thead>");
        if paged && place.top() && self.navigates(data, kept, layout, prefix.is_some()) {
            let shown = Shown {
                id,
                data,
                kept,
                width: &width,
                look,
                layout,
            };
            self.write_navigation(&shown, "top", prefix.take(), state, cx)?;
        }
        if self.navigating.bar.is_some_and(Place::top) {
            self.write_selection_bar(data, kept, &width, cx)?;
        }
        self.write_page_toolbars(false, &width, state, cx)?;
        let select_page = cx.text("antilia-table-select-page")?;
        let tools = self.tools(cells, cx)?;
        let named = tools.named;
        let extras_keep = extras_keep(cells);
        let out = cx.out();
        out.markup("<tr class=\"ant-data-table-headers\">");
        if selectable {
            out.markup("<th class=\"ant-data-table-selection\"");
            if named {
                out.attribute("data-dt-column-id", SELECTION_COLUMN);
                // Columns that share the table's width would leave it less than its check boxes take (#1058).
                let shared = cells
                    .iter()
                    .any(|cells| cells.header.is_some_and(|(_, column)| column.share().is_some()));
                if shared {
                    out.attribute("data-min-width", SELECTION_LEAST);
                }
            }
            out.markup(">");
        }
        match self.selection {
            Selection::None => {}
            Selection::One => out.markup("</th>"),
            Selection::Many => {
                let all = !data.rows().is_empty() && data.rows().iter().all(selected);
                let some = !all && data.rows().iter().any(selected);
                out.markup("<input type=\"checkbox\"");
                out.attribute("class", &look.classes(&[Part::TABLE_SELECT_PAGE]));
                out.attribute("data-dt-action", SELECT_PAGE_ACTION);
                out.attribute("data-dt-action-unchecked", DESELECT_PAGE_ACTION);
                out.attribute("aria-label", &select_page);
                if all {
                    out.markup(" checked");
                }
                if some {
                    out.markup(" data-dt-indeterminate");
                }
                out.markup("></th>");
            }
        }
        let links = if enabled {
            self.sort_keys()
                .into_iter()
                .map(|key| {
                    let url = cx.link_url(&link_event(&format!("{SORT_ACTION_PREFIX}{key}"), None));
                    (key.to_owned(), url)
                })
                .collect()
        } else {
            Vec::new()
        };
        let headers = Headers::new(self.sort_of(kept.table()).cloned(), links).with_tools(tools);
        for cells in cells {
            if let Some((column_markup, column)) = cells.header {
                cx.render_child(column_markup.id(), column, column_markup, &headers)?;
                continue;
            }
            let Some(Extras {
                column: Some((class, header, _)),
                ..
            }) = extras
            else {
                continue;
            };
            let out = cx.out();
            out.markup("<th");
            out.attribute("class", class);
            if named {
                out.attribute("data-dt-column-id", EXTRAS_COLUMN);
            }
            if extras_keep {
                out.attribute("data-min-width", &extras_least(&cells.source).to_string());
            }
            out.markup("><div class=\"ant-data-table-header\"><span class=\"ant-data-table-sort-title\">");
            out.text(header);
            out.markup("</span></div></th>");
        }
        if let Some(class) = &filler {
            let out = cx.out();
            out.markup("<th");
            out.attribute("class", class);
            out.markup(" data-resizable-skip=\"true\" aria-hidden=\"true\"></th>");
        }
        let height = self.navigating.height;
        let veiled = self.navigating.rows_veil.then(|| rows_id(id));
        cx.out().markup("</tr></thead><tbody");
        if height.is_none() {
            write_rows_veil(cx.out(), veiled.as_deref());
        }
        cx.out().markup(">");
        if let Some(height) = height {
            let out = cx.out();
            out.markup("<tr class=\"ant-data-table-body-row\"><td class=\"ant-data-table-body-cell\"");
            out.attribute("colspan", &width);
            out.markup("><div class=\"antilia-scrollbar\"><div class=\"ant-data-table-body\"");
            out.attribute("data-dt-body-height", &height.value());
            write_rows_veil(out, veiled.as_deref());
            out.markup("><table role=\"presentation\"");
            out.attribute("class", &format!("{} {ROWS_CLASS}", look.classes(&[Part::TABLE])));
            out.markup("><colgroup>");
            for _ in 0..columns {
                out.markup("<col>");
            }
            out.markup("</colgroup><tbody>");
        }
        let order = kept.selection().map_or(&[][..], TableState::order);
        match &self.json {
            Some(json) => {
                let url = match json.mounted {
                    Some(url) => url(json.reading.sort_of(kept.table()), kept.table().filter(), cx)?,
                    None => crate::input::without_state(&cx.resource_url(json::ROWS_RESOURCE)),
                };
                self.json_rows_of(
                    json,
                    &url,
                    id,
                    cells,
                    filler.as_deref(),
                    data,
                    order,
                    &selected,
                    look,
                    cx,
                )?;
            }
            None => {
                let rows = ordered(data.rows(), order);
                self.rows(id, cells, filler.as_deref(), data, &rows, 0, &selected, look, state, cx)?;
            }
        }
        if data.has_more() {
            let path = cx.path().clone();
            write_more(&path, columns, cx)?;
        }
        let out = cx.out();
        if height.is_some() {
            out.markup("</tbody></table></div></div></td></tr>");
        }
        out.markup("</tbody>");
        let footed = cells.iter().any(|cells| cells.footer.is_some());
        let bar = self.navigating.bar.is_some_and(Place::bottom) && self.selection == Selection::Many;
        let below = paged && place.bottom() && self.navigates(data, kept, layout, prefix.is_some());
        let own = self.toolbars.iter().any(|toolbar| toolbar.below);
        if !(footed || own || bar || below || self.json.is_some()) {
            return Ok(());
        }
        out.markup("<tfoot>");
        if let Some(json) = self.json.as_ref().filter(|_| footed) {
            // A lazy table's footer is filled by the module, with its rows.
            let footer = data.footer().filter(|_| !json.lazy).cloned().unwrap_or(Value::Null);
            let mut row = String::new();
            if selectable {
                row.push_str("<td class=\"ant-data-table-selection\"></td>");
            }
            for cells in cells {
                let filled = cells
                    .footer
                    .and_then(|footer| json::module_cell(cells.css_class, footer).ok());
                match filled {
                    Some(cell) => row.push_str(&cell),
                    None => {
                        let mut cell = HtmlWriter::new();
                        cell.markup("<td");
                        if let Some(class) = cells.css_class {
                            cell.attribute("class", class);
                        }
                        cell.markup(">");
                        if let Some(template) = cells.footer {
                            cell.trusted(&TrustedHtml::trust(fill(template, &footer, &Value::Null)));
                        }
                        cell.markup("</td>");
                        row.push_str(&cell.into_string());
                    }
                }
            }
            if let Some(class) = &filler {
                let mut cell = HtmlWriter::new();
                write_filler(&mut cell, class);
                row.push_str(&cell.into_string());
            }
            let filled = json::fill(&row, &json::Filling::Footer(&footer));
            out.markup("<tr");
            out.attribute("class", &look.classes(&[Part::TABLE_FOOTER]));
            out.markup(">");
            out.trusted(&TrustedHtml::trust(filled));
            out.markup("</tr>");
        } else if footed {
            let footer = data.footer().cloned().unwrap_or(Value::Null);
            out.markup("<tr");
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
                out.markup(">");
                if let Some(template) = cells.footer {
                    out.trusted(&TrustedHtml::trust(fill(template, &footer, &Value::Null)));
                }
                out.markup("</td>");
            }
            if let Some(class) = &filler {
                write_filler(out, class);
            }
            out.markup("</tr>");
        }
        if self.json.is_some() {
            let error = cx.text("antilia-table-rows-error")?;
            let out = cx.out();
            out.markup("<tr");
            out.attribute("class", json::ROWS_ERROR_CLASS);
            out.markup(" hidden><td");
            out.attribute("colspan", &width);
            out.markup(" role=\"alert\">");
            out.text(&error);
            out.markup("</td></tr>");
        }
        self.write_page_toolbars(true, &width, state, cx)?;
        if bar {
            self.write_selection_bar(data, kept, &width, cx)?;
        }
        if below {
            let shown = Shown {
                id,
                data,
                kept,
                width: &width,
                look,
                layout,
            };
            self.write_navigation(&shown, "bottom", prefix, state, cx)?;
        }
        cx.out().markup("</tfoot>");
        Ok(())
    }

    /// Writes a full-width row for each toolbar of the page's own above the headers, or `below` the rows.
    fn write_page_toolbars(&self, below: bool, width: &str, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        for toolbar in self.toolbars.iter().filter(|toolbar| toolbar.below == below) {
            let out = cx.out();
            out.markup("<tr class=\"ant-data-table-page-toolbar\"><td");
            out.attribute("colspan", width);
            out.markup(">");
            cx.render_child(&toolbar.id, toolbar.component.as_ref(), toolbar_markup(), state)?;
            cx.out().markup("</td></tr>");
        }
        Ok(())
    }

    /// Whether a navigation holds more than what it shows of how many rows: its prefix, when `prefixed`, the choice of
    /// the rows a page shows, the navigator, the table's actions or how many rows are selected.
    fn navigates(&self, data: &TableData<R>, kept: &Kept<F>, layout: &Layout, prefixed: bool) -> bool {
        prefixed
            || !self.navigating.choices.is_empty()
            || self.navigator(data)
            || self.acts(self.counted(data, kept) > 0, layout)
    }

    /// Whether the navigation has the links of the pages: when the rows fill more than one page, or always if asked.
    fn navigator(&self, data: &TableData<R>) -> bool {
        self.navigating.navigator_always || data.pages() > 1
    }

    /// How many rows the navigation says are selected; none when it does not say it.
    fn counted(&self, data: &TableData<R>, kept: &Kept<F>) -> u64 {
        match (self.selection, kept.selection()) {
            _ if !self.navigating.count => 0,
            (Selection::None, _) | (_, None) => 0,
            (_, Some(selection)) => selection.selected_count(data.count()),
        }
    }

    /// Whether the navigation has the table's actions, its column chooser, its exports or, when `counted`, how many
    /// rows are selected.
    fn acts(&self, counted: bool, layout: &Layout) -> bool {
        !self.navigating.toolbar.is_empty() || counted || !layout.chooser.is_empty() || !self.exports.is_empty()
    }

    /// Writes a row of the navigation, at `place`, `top` or `bottom`: `prefix` before all; the choice of the rows a
    /// page shows; what it shows of how many rows, and the links of the pages, which have no URL where they lead
    /// nowhere, or in a table that is disabled; the table's actions and how many rows are selected.
    fn write_navigation(
        &self,
        shown: &Shown<'_, R, F>,
        place: &str,
        prefix: Option<Prefix<'_, S>>,
        state: &S,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let Shown {
            id, data, width, look, ..
        } = *shown;
        let count = u64::try_from(data.rows().len()).unwrap_or(u64::MAX);
        let label = if count > 0 {
            let args = Args::new()
                .with("from", data.first().saturating_add(1))
                .with("to", data.first().saturating_add(count))
                .with("of", data.count());
            cx.text_with("antilia-table-rows", &args)?
        } else {
            cx.text("antilia-table-no-rows")?
        };
        let last = last_page(data.count(), data.per_page());
        let pages = data.pages() > 0;
        let buttons = [
            (
                FIRST_PAGE_ACTION,
                "first",
                "&lt;&lt;",
                "antilia-table-first",
                pages && data.page() > 0,
            ),
            (
                PREVIOUS_PAGE_ACTION,
                "prev",
                "&lt;",
                "antilia-table-previous",
                pages && data.page() > 0,
            ),
            (
                NEXT_PAGE_ACTION,
                "next",
                "&gt;",
                "antilia-table-next",
                pages && data.page() < last,
            ),
            (
                LAST_PAGE_ACTION,
                "last",
                "&gt;&gt;",
                "antilia-table-last",
                pages && data.page() < last,
            ),
        ];
        let enabled = cx.is_enabled();
        let navigator = self.navigator(data);
        let mut links = Vec::with_capacity(buttons.len());
        for (action, class, text, title, leads) in buttons.into_iter().filter(|_| navigator) {
            let url = (enabled && leads).then(|| cx.link_url(&link_event(action, None)));
            links.push((action, class, text, cx.text(title)?, leads, url));
        }
        let mut numbers = Vec::new();
        let around = if navigator {
            pages_around(data.page(), data.pages(), self.navigating.page_links)
        } else {
            0..0
        };
        for page in around {
            let action = format!("{PAGE_ACTION_PREFIX}{page}");
            let current = page == data.page();
            let url = (enabled && !current).then(|| cx.link_url(&link_event(&action, None)));
            let number = page.saturating_add(1);
            let title = cx.text_with("antilia-table-page", &Args::new().with("page", number))?;
            numbers.push((action, number, title, current, url));
        }
        let mut out = std::mem::take(cx.out());
        out.markup("<tr class=\"navigation\"><td");
        out.attribute("colspan", width);
        out.markup("><div class=\"ant-data-table-navigation\">");
        *cx.out() = out;
        let (first, last) = match prefix {
            Some(prefix) if prefix.after_actions => (None, Some(prefix)),
            prefix => (prefix, None),
        };
        if let Some(prefix) = first {
            prefix.write(id, self.navigating.rows_veil, state, cx)?;
        }
        self.page_size(id, place, data, look, cx)?;
        let out = cx.out();
        out.markup("<div class=\"ant-data-table-paging\"><div");
        out.attribute("class", &look.classes(&[Part::TABLE_NAVIGATOR_LABEL]));
        out.markup("><div data-bails-navigation=\"label\" role=\"status\">");
        out.text(&label);
        out.markup("</div></div>");
        if navigator {
            out.markup("<div class=\"navigator\"><div");
            let pages = look.classes(&[Part::TABLE_PAGES]);
            if !pages.is_empty() {
                out.attribute("class", &pages);
            }
            out.markup(">");
            let link = look.added_classes(&[Part::TABLE_PAGE_LINK]);
            let mut numbers = numbers.into_iter();
            for (action, class, text, title, leads, url) in links {
                if action == NEXT_PAGE_ACTION {
                    for (action, number, title, current, url) in numbers.by_ref() {
                        out.markup("<span class=\"goto\"><a");
                        if !link.is_empty() {
                            out.attribute("class", &link);
                        }
                        out.attribute("data-dt-action", &action);
                        out.attribute("title", &title);
                        if current {
                            out.markup(" aria-disabled=\"true\" aria-current=\"page\"");
                        }
                        if let Some(url) = url {
                            out.attribute("href", &url);
                        }
                        out.markup("><span>");
                        out.text(&number.to_string());
                        out.markup("</span></a></span>");
                    }
                }
                out.markup("<a");
                if link.is_empty() {
                    out.attribute("class", class);
                } else {
                    out.attribute("class", &format!("{class} {link}"));
                }
                out.attribute("data-dt-action", action);
                out.attribute("title", &title);
                if !leads {
                    out.markup(" aria-disabled=\"true\"");
                }
                if let Some(url) = url {
                    out.attribute("href", &url);
                }
                out.markup(">");
                out.markup(text);
                out.markup("</a>");
            }
            out.markup("</div></div>");
        }
        out.markup("</div>");
        self.toolbar(shown, last, state, cx)?;
        cx.out().markup("</div></td></tr>");
        Ok(())
    }

    /// Writes the choice of the rows a page shows, when the user may choose them, in the navigation at `place`.
    fn page_size(
        &self,
        id: &str,
        place: &str,
        data: &TableData<R>,
        look: &Look,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let choices = &self.navigating.choices;
        if choices.is_empty() {
            return Ok(());
        }
        let label = cx.text("antilia-table-rows-per-page")?;
        let values: Vec<(String, String)> = choices
            .iter()
            .map(|rows| (rows.to_string(), rows.to_string()))
            .collect();
        let chosen = choices.iter().position(|rows| *rows == data.per_page()).unwrap_or(0);
        let mut out = std::mem::take(cx.out());
        out.markup("<label class=\"ant-data-table-page-size\"><span>");
        out.text(&label);
        out.markup("</span>");
        crate::dropdown::write_choice(
            &mut out,
            cx,
            look,
            &format!("{id}-rows-{place}"),
            &values,
            chosen,
            &[("data-dt-action", ROWS_PER_PAGE_ACTION)],
        )?;
        out.markup("</label>");
        *cx.out() = out;
        Ok(())
    }

    /// Writes the table's actions, then `last`, and how many rows are selected, when it has any.
    fn toolbar(
        &self,
        shown: &Shown<'_, R, F>,
        last: Option<Prefix<'_, S>>,
        state: &S,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let Shown {
            id,
            data,
            kept,
            look,
            layout,
            ..
        } = *shown;
        let selected = self.counted(data, kept);
        let counted = selected > 0;
        if !self.acts(counted, layout) && last.is_none() {
            return Ok(());
        }
        let chooser = if layout.chooser.is_empty() {
            None
        } else {
            Some((cx.text(&self.arranging.chooser_label)?, cx.text("antilia-table-apply")?))
        };
        let enabled = cx.is_enabled();
        let mut labels = Vec::with_capacity(self.navigating.toolbar.len());
        for (action, _) in &self.navigating.toolbar {
            let url = enabled.then(|| cx.link_url(&link_event(action.name(), None)));
            labels.push((cx.text(action.label())?, url));
        }
        let mut exports = Vec::with_capacity(self.exports.len());
        for export in &self.exports {
            let action = export.format.action();
            let url = enabled.then(|| cx.link_url(&link_event(action, None)));
            let mut label = cx.text(export.label())?;
            if data.count() > export.most() && self.selected_keys(kept).is_none() {
                let args = Args::new().with("label", label).with("count", export.most());
                label = cx.text_with("antilia-table-export-most", &args)?;
            }
            exports.push((export.format, label, url));
        }
        let count = if counted {
            let args = Args::new().with("count", selected);
            Some((
                cx.text_with("antilia-table-selected-count", &args)?,
                cx.text("antilia-table-clear-selection")?,
            ))
        } else {
            None
        };
        let out = cx.out();
        out.markup("<div class=\"ant-data-table-actions\">");
        let write_actions = |out: &mut HtmlWriter, last: bool| {
            for ((action, _), (label, url)) in self.navigating.toolbar.iter().zip(&labels) {
                if action.is_last() != last {
                    continue;
                }
                out.markup("<span><a role=\"button\" class=\"ant-data-table-action ant-data-table-icon-action\"");
                out.attribute("data-dt-action", action.name());
                out.attribute("title", label);
                out.attribute("aria-label", label);
                match url {
                    Some(url) => out.attribute("href", url),
                    None => out.markup(" aria-disabled=\"true\""),
                }
                out.markup(">");
                action.icon().write(out);
                out.markup("</a></span>");
            }
        };
        write_actions(out, false);
        if let Some((title, apply)) = chooser {
            write_chooser(
                out,
                &layout.chooser,
                &title,
                self.arranging.chooser_icon,
                &apply,
                enabled,
                self.pushed.is_some(),
            );
        }
        for (format, label, url) in &exports {
            out.markup("<span><a role=\"button\"");
            out.attribute("class", &look.classes(&[Part::TABLE_ACTION, format.part()]));
            out.attribute("data-dt-action", format.action());
            out.attribute("title", label);
            out.attribute("aria-label", label);
            match url {
                Some(url) => out.attribute("href", url),
                None => out.markup(" aria-disabled=\"true\""),
            }
            out.markup(">");
            format.icon().write(out);
            out.markup("</a></span>");
        }
        write_actions(out, true);
        if let Some(last) = last {
            last.write(id, self.navigating.rows_veil, state, cx)?;
        }
        let out = cx.out();
        if let Some((count, clear)) = count {
            out.markup("<span class=\"ant-data-table-selection-count\"><span role=\"status\">");
            out.text(&count);
            out.markup("</span><button type=\"button\" class=\"ant-data-table-selection-clear\"");
            out.attribute("data-dt-action", CLEAR_SELECTION_ACTION);
            out.attribute("title", &clear);
            out.attribute("aria-label", &clear);
            if !enabled {
                out.markup(" aria-disabled=\"true\"");
            }
            out.markup(">");
            self.navigating.clear_icon.write(out);
            out.markup("</button></span>");
        }
        out.markup("</div>");
        Ok(())
    }

    /// Writes the bar of a table whose rows many may be selected, which offers to select every row the filter keeps
    /// once those of its page are, and to clear them once they are; hidden otherwise.
    fn write_selection_bar(
        &self,
        data: &TableData<R>,
        kept: &Kept<F>,
        width: &str,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        if self.selection != Selection::Many {
            return Ok(());
        }
        let Some(selection) = kept.selection() else {
            return Ok(());
        };
        let rows = data.rows();
        let shown = u64::try_from(rows.len()).unwrap_or(u64::MAX);
        let page = !rows.is_empty() && rows.iter().all(|row| selection.is_selected(&row.key()));
        let all = selection.is_all_selected() && data.count() > 0;
        let total = Args::new().with("total", data.count());
        let said = if all {
            Some((
                cx.text_with("antilia-table-all-selected", &total)?,
                CLEAR_SELECTION_ACTION,
                cx.text("antilia-table-clear-selection")?,
            ))
        } else if page && data.count() > shown {
            Some((
                cx.text_with("antilia-table-page-selected", &Args::new().with("count", shown))?,
                SELECT_ALL_ACTION,
                cx.text_with("antilia-table-select-all", &total)?,
            ))
        } else {
            None
        };
        let url = match &said {
            Some((_, action, _)) if cx.is_enabled() => Some(cx.link_url(&link_event(action, None))),
            _ => None,
        };
        let out = cx.out();
        out.markup("<tr class=\"ant-data-table-selection-toolbar\"");
        if said.is_none() {
            out.markup(" hidden");
        }
        out.markup("><td");
        out.attribute("colspan", width);
        out.markup(">");
        if let Some((message, action, link)) = said {
            out.markup("<span>");
            out.text(&message);
            out.markup("</span> <a");
            if let Some(url) = url {
                out.attribute("href", &url);
            }
            out.attribute("data-dt-action", action);
            out.markup(">");
            out.text(&link);
            out.markup("</a>");
        }
        out.markup("</td></tr>");
        Ok(())
    }

    /// Renders the rows of the last page of an infinite table, and the row that loads more, at `<table>:rows`, for the
    /// browser to add after those it shows (#1010).
    pub(crate) fn render_added(
        &self,
        table: &Markup,
        markup: &Markup,
        state: &S,
        extras: Option<&Extras<'_, S>>,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let path = cx.path().parent().unwrap_or_default();
        let kept = self.table(state)?;
        let data = (self.rows)(state);
        let session = cx.page_context().and_then(|page| page.session_key());
        let columns = self.columns_state(kept, session.as_ref());
        let after = extras.and_then(|extras| extras.after);
        let cells = self.arrange(self.cells(table, extras, cx)?, columns.as_ref(), after);
        let look = self.look.get(state, cx);
        let filler = self.has_filler(&cells).then(|| look.classes(&[Part::TABLE_FILLER]));
        let selected = |row: &R| kept.selection().is_some_and(|kept| kept.is_selected(&row.key()));
        let width = cells.len() + usize::from(self.selection != Selection::None) + usize::from(filler.is_some());
        let rows: Vec<&R> = data.rows().iter().collect();
        cx.open_tag(markup);
        cx.out().markup("<table><tbody>");
        self.rows(
            &path.markup_id(),
            &cells,
            filler.as_deref(),
            data,
            &rows,
            data.last_added(),
            &selected,
            &look,
            state,
            cx,
        )?;
        if data.has_more() {
            write_more(&path, width, cx)?;
        }
        cx.out().markup("</tbody></table>");
        cx.close_tag(markup);
        Ok(())
    }

    /// Whether the next rows of an infinite table can be added after those the browser shows, as `event` says, with
    /// nothing else of the table changing.
    fn adds(&self, event: &Event, state: &S) -> Result<bool> {
        let data = (self.rows)(state);
        let kept = self.table(state)?;
        let same = kept.selection().is_none_or(|kept| {
            let whole = self.selection == Selection::Many
                && !kept.is_all_selected()
                && data.rows().iter().all(|row| kept.is_selected(&row.key()));
            kept.order().is_empty() && kept.asking().is_none() && !whole
        });
        Ok(same
            && self.json.is_none()
            && self.toolbars.is_empty()
            && data.is_infinite()
            && data.has_more()
            && data.are_shown(event))
    }

    /// Shows the next page of an infinite table, its rows added after those shown.
    fn add_next(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let page = (self.rows)(state).page().saturating_add(1);
        self.table_mut(state)?.table_mut().set_page(page);
        let path = cx.path().as_str().to_owned();
        add_after(cx, &path, ROWS_SEGMENT, ADDED_CALL);
        Ok(())
    }

    /// The component at `<table>:rows`, of the table of `markup`.
    pub(crate) fn rows_child<'a>(&'a self, markup: &'a Markup) -> Box<dyn Component<S> + 'a> {
        Box::new(CellRows { table: self, markup })
    }

    /// In development, refuses a template of `cells` that takes a value the rows do not have, as `values`, the first
    /// one's, tells: its cells would be empty without a word (#1825). A column with a field that is not in `values`, as
    /// one `serde` renames, flattens or skips, is not checked: its rows have names it does not tell.
    fn check_placeholders(&self, cells: &[Cells<'_, R>], values: &Value, cx: &RenderContext<'_>) -> Result<()> {
        let Some(row) = values.as_object().filter(|_| cx.mode() == Mode::Development) else {
            return Ok(());
        };
        for cells in cells {
            let Some((markup, column)) = cells.header else {
                continue;
            };
            let names = column.fields().names();
            if column.bar().is_some()
                || self.component_of(markup.id()).is_some()
                || !names.iter().all(|name| row.contains_key(*name))
            {
                continue;
            }
            let unknown = template::paths(&cells.source)
                .into_iter()
                .find(|path| !row.contains_key(path.split('.').next().unwrap_or_default()));
            if let Some(path) = unknown {
                let fields: Vec<&str> = row.keys().map(String::as_str).collect();
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the column `{}` of the table, at {}, shows `{path}`, which its rows do not have: the column \
                         uses `{}`, and a row has `{}`",
                        markup.id(),
                        markup.location(),
                        names.join("`, `"),
                        fields.join("`, `"),
                    ),
                ));
            }
        }
        Ok(())
    }

    /// Writes `rows` from the index `from`, each with its id, its key, its number and its cells, its templates filled
    /// with its data.
    #[allow(clippy::too_many_arguments)]
    fn rows(
        &self,
        id: &str,
        cells: &[Cells<'_, R>],
        filler: Option<&str>,
        data: &TableData<R>,
        rows: &[&R],
        from: usize,
        selected: &dyn Fn(&R) -> bool,
        look: &Look,
        state: &S,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let select_row = cx.text("antilia-table-select-row")?;
        let enabled = cx.is_enabled();
        let within = cx.path().markup_id() != id;
        let table = if within {
            cx.path().parent().unwrap_or_default()
        } else {
            cx.path().clone()
        };
        let mut body = HtmlWriter::new();
        let mut keys = HashSet::new();
        for (index, &row) in rows.iter().enumerate().skip(from) {
            let key = row.key().to_string();
            if !self.components.is_empty() {
                checked_key(&key, &mut keys)?;
            }
            let number = data
                .first()
                .saturating_add(u64::try_from(index).unwrap_or(u64::MAX))
                .saturating_add(1);
            let is_selected = selected(row);
            let actions = self.actions_of(row);
            let mut reasons = Vec::with_capacity(actions.disabled.len());
            for (_, reason) in &actions.disabled {
                reasons.push(if reason.is_empty() {
                    String::new()
                } else {
                    cx.text(reason)?
                });
            }
            let values = serde_json::to_value(row).map_err(|error| {
                Error::new(
                    ErrorKind::Internal,
                    format!("the row `{key}` of the table does not serialize: {error}"),
                )
            })?;
            if index == from {
                self.check_placeholders(cells, &values, cx)?;
            }
            let meta = json!({ "key": key, "number": number, "selected": is_selected });
            let parity = if index % 2 == 0 {
                Part::TABLE_ROW_EVEN
            } else {
                Part::TABLE_ROW_ODD
            };
            let mut classes = look.classes(&[parity]);
            if is_selected {
                let more = look.classes(&[Part::TABLE_ROW_SELECTED]);
                if !more.is_empty() {
                    classes = format!("{classes} {more}");
                }
            }
            body.markup("<tr");
            body.attribute("id", &format!("{id}-row-{key}"));
            body.attribute("data-key", &key);
            body.attribute("data-number", &number.to_string());
            match &self.row_attributes {
                Some(attributes) => attributes(row).write_row(classes.trim(), &mut body)?,
                None => body.attribute("class", classes.trim()),
            }
            body.markup(">");
            if self.selection != Selection::None {
                body.markup("<td class=\"ant-data-table-selection\"><input type=\"checkbox\"");
                body.attribute("class", &look.classes(&[Part::TABLE_SELECT]));
                body.attribute("data-dt-action", SELECT_ACTION);
                body.attribute("data-dt-action-unchecked", DESELECT_ACTION);
                body.attribute("aria-label", &select_row);
                if is_selected {
                    body.markup(" checked");
                }
                body.markup("></td>");
            }
            for cells in cells {
                body.markup("<td");
                if let Some(class) = cells.css_class {
                    body.attribute("class", class);
                }
                body.markup(">");
                match cells.header.and_then(|(_, column)| Some((column.bar()?, column))) {
                    Some((bar, column)) => {
                        let value = column
                            .fields()
                            .names()
                            .first()
                            .and_then(|field| values[*field].as_f64());
                        body.markup("<div");
                        body.attribute("class", &bar_classes(look, bar.still));
                        body.markup(">");
                        write_bar(&mut body, look, &ProgressOptions::new(value));
                        body.markup("</div>");
                    }
                    None => match cells
                        .header
                        .and_then(|(markup, _)| Some((markup.id(), self.component_of(markup.id())?)))
                    {
                        Some((column, build)) => {
                            cx.out()
                                .trusted(&TrustedHtml::trust(std::mem::take(&mut body).into_string()));
                            let cell = build(row);
                            let row_cell = Via {
                                id: column,
                                inner: cell.as_ref(),
                            };
                            let row = Via {
                                id: &key,
                                inner: &row_cell,
                            };
                            if within {
                                cx.render_child(&key, &row_cell, cell_markup(), state)?;
                            } else {
                                cx.render_child(ROWS_SEGMENT, &row, cell_markup(), state)?;
                            }
                        }
                        None => {
                            let written = cells.header.and_then(|(_, column)| {
                                let text = column.shows()?(row);
                                let mut values = values.clone();
                                values[*column.fields().names().first()?] = Value::String(text);
                                Some(values)
                            });
                            let values = written.as_ref().unwrap_or(&values);
                            let shown = RowShown {
                                actions: &actions,
                                reasons: &reasons,
                                key: &key,
                                cx: enabled.then_some(&*cx),
                                table: &table,
                                values,
                            };
                            let template = cells.template.write(&shown);
                            body.trusted(&TrustedHtml::trust(fill(&template, values, &meta)));
                        }
                    },
                }
                body.markup("</td>");
            }
            if let Some(class) = filler {
                write_filler(&mut body, class);
            }
            body.markup("</tr>");
        }
        cx.out().trusted(&TrustedHtml::trust(body.into_string()));
        Ok(())
    }

    /// The row `row`, of the number `number`, as the data table module takes it (#455), its actions' reasons in
    /// the texts `text` gives.
    fn entry(
        &self,
        row: &R,
        number: u64,
        selected: bool,
        text: &dyn Fn(&str) -> Result<String>,
    ) -> Result<json::Entry> {
        let mut entry = json::entry(row, number, selected, self.actions_of(row), text)?;
        self.columns.each_child(&mut |id, column: &Column<R>| {
            if let Some(shown) = column.shows() {
                entry.show(id, shown(row));
            }
        });
        Ok(entry)
    }

    /// Writes the rows of a table of JSON rows (#455): the template of a row, as the module fills it, then the rows
    /// of `data`, filled from it, unless the module fetches them.
    #[allow(clippy::too_many_arguments)]
    fn json_rows_of(
        &self,
        json: &json::Json<R, F>,
        url: &str,
        id: &str,
        cells: &[Cells<'_, R>],
        filler: Option<&str>,
        data: &TableData<R>,
        order: &[String],
        selected: &dyn Fn(&R) -> bool,
        look: &Look,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        if json.reading.infinite != data.is_infinite() {
            return Err(Error::new(
                ErrorKind::Internal,
                "the reading of a table's JSON rows and the one the page loads its rows with are not both infinite \
                 or both paged",
            ));
        }
        if self.row_attributes.is_some() {
            return Err(Error::new(
                ErrorKind::Internal,
                "a table of JSON rows has `row_attributes`, which the data table module does not write",
            ));
        }
        let mut row = HtmlWriter::new();
        row.markup("<tr>");
        if self.selection != Selection::None {
            let select_row = cx.text("antilia-table-select-row")?;
            row.markup("<td class=\"ant-data-table-selection\"><input type=\"checkbox\"");
            row.attribute("class", &look.classes(&[Part::TABLE_SELECT]));
            row.attribute("data-dt-action", SELECT_ACTION);
            row.attribute("data-dt-action-unchecked", DESELECT_ACTION);
            row.attribute("aria-label", &select_row);
            row.markup("></td>");
        }
        for cells in cells {
            let column = cells.header.map(|(markup, _)| markup.id()).unwrap_or_default();
            let unfilled = |what: &str| {
                Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the column `{column}` of a table of JSON rows has {what}, which the data table module does not fill"
                    ),
                )
            };
            if cells.header.is_some_and(|(_, column)| column.bar().is_some()) {
                return Err(unfilled("a progress bar"));
            }
            if self.component_of(column).is_some() {
                return Err(unfilled("components"));
            }
            let shown = cells
                .header
                .filter(|(_, column)| column.shows().is_some())
                .and_then(|(markup, column)| {
                    let field = column.fields().names().first()?;
                    Some(template::renamed(&cells.source, field, &json::shown_path(markup.id())))
                });
            let source = shown.as_deref().unwrap_or(&cells.source);
            let cell = json::module_cell(cells.css_class, source).map_err(|what| unfilled(&what))?;
            row.trusted(&TrustedHtml::trust(cell));
        }
        if let Some(class) = filler {
            write_filler(&mut row, class);
        }
        row.markup("</tr>");
        let row = row.into_string();
        let out = cx.out();
        out.markup("<template");
        for (name, value) in json.template_attributes(url, data.first(), data.per_page(), json.listed(data.count())) {
            out.attribute(name, &value);
        }
        out.markup(">");
        out.trusted(&TrustedHtml::trust(row.clone()));
        out.markup("</template>");
        if json.lazy {
            return Ok(());
        }
        let classes = look.classes(&[Part::TABLE_ROW_SELECTED]);
        let classes: Vec<&str> = classes.split_ascii_whitespace().collect();
        let enabled = cx.is_enabled();
        let mut body = String::new();
        for (index, shown) in ordered(data.rows(), order).into_iter().enumerate() {
            let number = data
                .first()
                .saturating_add(u64::try_from(index).unwrap_or(u64::MAX))
                .saturating_add(1);
            let entry = self.entry(shown, number, selected(shown), &|key| cx.text(key))?;
            if index == 0 {
                self.check_placeholders(cells, &entry.data, cx)?;
            }
            let element = format!("{id}-row-{}", entry.key);
            let link = |action: &str| cx.link_url(&link_event(action, Some(&entry.key)));
            body.push_str(&json::fill(
                &row,
                &json::Filling::Row {
                    entry: &entry,
                    index,
                    selected: &classes,
                    id: Some(&element),
                    link: enabled.then_some(&link as &dyn Fn(&str) -> String),
                },
            ));
        }
        cx.out().trusted(&TrustedHtml::trust(body));
        Ok(())
    }

    /// Answers the table's resource `name` as [`on_resource`](Component::on_resource) does, its rows read in `page`:
    /// with `None`, as for a detail without its master (#933), no rows and no export.
    pub(crate) fn resource_within<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a S,
        cx: &'a ResourceContext<'_>,
        page: Option<PageContext<'a>>,
    ) -> BoxFuture<'a, Result<Answer>> {
        if name == json::ROWS_RESOURCE && self.json.is_some() {
            return Box::pin(self.json_answer(params, state, cx, page));
        }
        Box::pin(async move {
            let page = page
                .ok_or_else(|| Error::forbidden("the rows of a detail are exported without the row of their master"))?;
            self.exported(name, state, cx, page).await
        })
    }

    /// Answers the module's request of the rows (#455), as the contract's `rows.schema.json` has it: those it asks
    /// for, in the table's sort and filter, or the row of the key it asks for among them.
    async fn json_answer(
        &self,
        params: &Params,
        state: &S,
        cx: &ResourceContext<'_>,
        page: Option<PageContext<'_>>,
    ) -> Result<Answer> {
        let json = self
            .json
            .as_ref()
            .ok_or_else(|| Error::new(ErrorKind::NotFound, "the table has no JSON rows"))?;
        let asked = json::asked(params)?;
        let Some(page) = page else {
            let count = asked.count.unwrap_or(json.reading.per_page).clamp(1, MOST_ROWS_ASKED);
            return json.answer(&asked, count, (Vec::new(), 0, None), |_, _| Ok(Value::Null));
        };
        let (read, count) = {
            let kept = self.table(state)?;
            let table = kept.table();
            let per_page = kept
                .selection()
                .and_then(TableState::per_page)
                .filter(|rows| (1..=MOST_PER_PAGE).contains(rows))
                .unwrap_or(json.reading.per_page);
            let count = asked.count.unwrap_or(per_page).min(MOST_ROWS_ASKED);
            let end = json.listed(u64::MAX);
            let read = json.window(
                asked.first,
                count,
                end,
                json.reading.sort_of(table),
                table.filter(),
                &page,
            );
            (read, count)
        };
        let window = read.await?;
        let kept = self.table(state)?;
        json.answer(&asked, count, window, |row, number| {
            let selected = kept.selection().is_some_and(|kept| kept.is_selected(&row.key()));
            Ok(self.entry(row, number, selected, &|key| cx.text(key))?.to_json())
        })
    }
}

fn write_filler(out: &mut HtmlWriter, class: &str) {
    out.markup("<td");
    out.attribute("class", class);
    out.markup(" aria-hidden=\"true\"></td>");
}

/// Refuses the key of a row whose cells are components that is no path segment, or that the page shows twice.
fn checked_key(key: &str, seen: &mut HashSet<String>) -> Result<()> {
    let problem = if !ComponentPath::is_valid_segment(key) {
        "is no path segment (ASCII letters, digits, `_` and `-`)"
    } else if !seen.insert(key.to_owned()) {
        "comes twice on the page"
    } else {
        return Ok(());
    };
    Err(Error::new(
        ErrorKind::Internal,
        format!("the key `{key}` of a row of a table whose cells are components {problem}"),
    ))
}

/// A step of the path of a cell's component, `rows` or the row's key, which renders the next as its child `id` and
/// writes nothing of its own.
pub(crate) struct Via<'a, S> {
    pub(crate) id: &'a str,
    pub(crate) inner: &'a dyn Component<S>,
}

impl<S> Component<S> for Via<'_, S> {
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

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_child(self.id, self.inner, markup, state)
    }
}

impl<S, R: Keyed, F, C> RowPresence<S> for AntiliaTable<S, R, F, C> {
    fn each_row(&self, state: &S, row: &mut bails::hooks::EachRow<'_>) -> Result<()> {
        self.row_hooks.each_row((self.rows)(state).rows(), row)
    }

    fn presence(&self, state: &S, row: &KeptRow, presence: Presence, cx: &mut HookContext<'_>) {
        self.row_hooks.presence(state, row, presence, cx);
    }
}

/// The rows of a table whose cells are components, each at its key, where an event finds them among those the page
/// loaded.
struct CellRows<'a, S, R, F, C> {
    table: &'a AntiliaTable<S, R, F, C>,
    markup: &'a Markup,
}

impl<S, R, F, C> CellRows<'_, S, R, F, C> {
    fn row(&self, row: &R) -> Box<CellRow<'_, S, R, F, C>>
    where
        R: Clone,
    {
        Box::new(CellRow {
            table: self.table,
            row: row.clone(),
        })
    }
}

impl<S, R, F, C> Component<S> for CellRows<'_, S, R, F, C>
where
    S: Send + Sync,
    R: Keyed + Serialize + Clone + Send + Sync,
    F: 'static,
    C: EachChild<Column<R>> + Send + Sync,
{
    /// The rows added to an infinite table; the table renders the others.
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        self.table.render_added(self.markup, markup, state, None, cx)
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'b>(&'b self, _markup: &'b Markup, state: &S, id: &str) -> Option<Child<'b, S>> {
        let row = (self.table.rows)(state).find(id)?;
        Some(Child::owned(self.row(row), cell_markup()))
    }

    fn find_children<'b>(&'b self, _markup: &'b Markup, state: &S, ids: &[&str]) -> Vec<Option<Child<'b, S>>> {
        find_each(ids, (self.table.rows)(state).rows(), |row| row.key().to_string())
            .into_iter()
            .map(|row| Some(Child::owned(self.row(row?), cell_markup())))
            .collect()
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for row in (self.table.rows)(state).rows() {
            visit(&row.key().to_string(), Child::owned(self.row(row), cell_markup()))?;
        }
        Ok(())
    }
}

/// A row of a table whose cells are components, with the component of each of those cells.
struct CellRow<'a, S, R, F, C> {
    table: &'a AntiliaTable<S, R, F, C>,
    row: R,
}

impl<S, R, F, C> Component<S> for CellRow<'_, S, R, F, C>
where
    S: Send + Sync,
    R: Keyed + Serialize + Clone + Send + Sync,
    F: 'static,
    C: EachChild<Column<R>> + Send + Sync,
{
    /// The table renders the cells.
    fn render(&self, _markup: &Markup, _state: &S, _cx: &mut RenderContext<'_>) -> Result<()> {
        Ok(())
    }

    fn child<'b>(&'b self, _markup: &'b Markup, _state: &S, id: &str) -> Option<Child<'b, S>> {
        let build = self.table.component_of(id)?;
        Some(Child::owned(build(&self.row), cell_markup()))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for cells in &self.table.components {
            visit(&cells.column, Child::owned((cells.build)(&self.row), cell_markup()))?;
        }
        Ok(())
    }
}

/// Writes the row of the infinite table at `path`, `columns` wide, that loads more rows.
fn write_more(path: &ComponentPath, columns: usize, cx: &mut RenderContext<'_>) -> Result<()> {
    let more = cx.text("antilia-table-more")?;
    let url = cx
        .is_enabled()
        .then(|| cx.link_url_at(path, &link_event(MORE_ACTION, None)));
    let out = cx.out();
    out.markup("<tr");
    out.attribute("class", MORE_CLASS);
    out.markup("><td");
    out.attribute("colspan", &columns.to_string());
    out.markup("><a");
    if let Some(url) = url {
        out.attribute("href", &url);
    }
    out.attribute("data-dt-action", MORE_ACTION);
    out.markup(">");
    out.text(&more);
    out.markup("</a></td></tr>");
    Ok(())
}

/// The rows in the order a push gave them (#413): `order` when it names each of them once, else as they are.
fn ordered<'r, R: Keyed>(rows: &'r [R], order: &[String]) -> Vec<&'r R> {
    if order.is_empty() || order.len() != rows.len() {
        return rows.iter().collect();
    }
    let mut keyed: Vec<Option<(String, &R)>> = rows.iter().map(|row| Some((row.key().to_string(), row))).collect();
    let mut placed = Vec::with_capacity(rows.len());
    for key in order {
        let found = keyed
            .iter_mut()
            .find(|row| row.as_ref().is_some_and(|(own, _)| own == key))
            .and_then(Option::take);
        match found {
            Some((_, row)) => placed.push(row),
            None => return rows.iter().collect(),
        }
    }
    placed
}

/// A column of the table's HTML, of rows `R`, or the one a component built on the table adds.
struct Cells<'m, R> {
    /// Its markup, the element with its `bails:id`, and its component, which writes its header; `None` for the
    /// column a component adds, whose header that writes.
    header: Option<(&'m Markup, &'m Column<R>)>,
    /// The template of its cells.
    template: Template,
    /// The template of its cells as written.
    source: String,
    /// Its CSS class.
    css_class: Option<&'m str>,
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
            Node::PathAttribute(attribute) => out.attribute(attribute.name(), &cx.url_of_path(attribute.path())?),
            Node::PageAttribute(link) => cx.write_page_attribute(link, &mut out)?,
            _ => {
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the column `{}` at {} holds components, which a template of the table cannot",
                        column.id(),
                        column.location()
                    ),
                ));
            }
        }
    }
    Ok(out.into_string())
}

/// Writes the column chooser of the table's navigation, titled `title` and drawn as `icon`, whose button `apply` sends the columns chosen
/// among `columns`, each with its id, the text of its header and whether it is shown.
fn write_chooser(
    out: &mut bails::HtmlWriter,
    columns: &[(String, String, bool)],
    title: &str,
    icon: Icon,
    apply: &str,
    enabled: bool,
    pushed: bool,
) {
    out.markup("<span><details class=\"ant-data-table-column-chooser\"");
    // An update leaves the chooser open, with its ticks, until what the server renders in it changes (#643).
    if pushed {
        let drawn = format!("{columns:?}{title:?}{icon:?}{apply:?}{enabled}");
        out.attribute(bails::ajax::WIDGET_ATTRIBUTE, &crate::code_editor::version(&drawn));
    }
    out.markup("><summary class=\"ant-data-table-action\"");
    out.attribute("title", title);
    out.attribute("aria-label", title);
    out.markup(">");
    icon.write(out);
    out.markup(
        "</summary>\
         <div class=\"ant-data-table-column-chooser-menu\" role=\"group\"",
    );
    out.attribute("aria-label", title);
    out.markup("><ul>");
    for (id, header, shown) in columns {
        out.markup("<li><button type=\"button\" class=\"ant-data-table-column-chooser-column\"");
        out.attribute("data-dt-column", id);
        out.attribute("aria-pressed", if *shown { "true" } else { "false" });
        out.markup("><span class=\"ant-data-table-column-chooser-tick\" aria-hidden=\"true\">&#10003;</span><span>");
        out.text(header);
        out.markup("</span></button></li>");
    }
    out.markup(
        "</ul><button type=\"button\" class=\"ant-data-table-button ant-data-table-button-primary\" data-dt-apply=\"\"",
    );
    out.attribute("data-dt-action", SHOW_COLUMNS_ACTION);
    if !enabled {
        out.markup(" disabled");
    }
    out.markup(">");
    out.text(apply);
    out.markup("</button></div></details></span>");
}

fn no_key(action: &str) -> Error {
    Error::new(ErrorKind::BadRequest, format!("the action `{action}` names no row"))
}

impl<S, R, F, C> Component<S> for AntiliaTable<S, R, F, C>
where
    S: Send + Sync,
    R: Keyed + Serialize + Clone + Send + Sync + 'static,
    F: 'static,
    C: EachChild<Column<R>> + Send + Sync,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        self.render_with(markup, state, None, cx)
    }

    /// Its search loads nothing; the components of its cells, built for each row, may.
    fn is_loadless(&self) -> bool {
        self.components.is_empty() && self.toolbars.iter().all(|toolbar| toolbar.component.is_loadless())
    }

    /// Its search carries none; the types of the components of its cells say whether they may.
    fn is_handleless(&self) -> bool {
        self.components.iter().all(|cells| cells.handleless)
            && self.toolbars.iter().all(|toolbar| toolbar.component.is_handleless())
    }

    /// The table renders itself again when its rows sort or turn (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    fn hears_presence(&self) -> bool {
        self.row_presence().is_some()
    }

    fn row_presence(&self) -> Option<&dyn RowPresence<S>> {
        (self.json.is_none() && !self.row_hooks.is_empty()).then_some(self as &dyn RowPresence<S>)
    }

    /// The components of the cells, at `rows:<key>:<column>` ([`component_cells`](Self::component_cells)), the
    /// search, at `search` ([`search`](AntiliaTable::search)), and the page's toolbars, at `toolbar<n>`
    /// ([`top_toolbar`](Self::top_toolbar)).
    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        match id {
            ROWS_SEGMENT if !self.components.is_empty() || (self.rows)(state).is_infinite() => {
                Some(Child::owned(self.rows_child(markup), cell_markup()))
            }
            SEARCH_SEGMENT => self
                .search
                .as_deref()
                .map(|search| Child::borrowed(search, crud::navigation_search_markup())),
            _ => self
                .toolbars
                .iter()
                .find(|toolbar| toolbar.id == id)
                .map(|toolbar| Child::borrowed(toolbar.component.as_ref(), toolbar_markup())),
        }
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        if let Some(search) = self.search.as_deref() {
            visit(
                SEARCH_SEGMENT,
                Child::borrowed(search, crud::navigation_search_markup()),
            )?;
        }
        for toolbar in &self.toolbars {
            visit(
                &toolbar.id,
                Child::borrowed(toolbar.component.as_ref(), toolbar_markup()),
            )?;
        }
        if self.components.is_empty() {
            return Ok(());
        }
        visit(ROWS_SEGMENT, Child::owned(self.rows_child(markup), cell_markup()))
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        if event.name() == PUSH_EVENT
            && let Some(topic) = &self.pushed
        {
            return Box::pin(ready(self.pushed(event, topic, state, cx)));
        }
        if event.form().get(ACTION_FIELD) == Some(RECOUNT_ACTION)
            && self.json.as_ref().is_some_and(|json| json.reading.infinite)
        {
            return Box::pin(ready(self.recounted(event, state, cx)));
        }
        if event.name() == ACTION_EVENT && event.form().get(ACTION_FIELD) == Some(MORE_ACTION) {
            match self.adds(event, state) {
                Ok(true) => return Box::pin(ready(self.add_next(state, cx))),
                Ok(false) => {}
                Err(error) => return Box::pin(ready(Err(error))),
            }
        }
        let most = match event.form().get(ACTION_FIELD) {
            Some(SHOW_COLUMNS_ACTION) => MOST_CHOSEN,
            Some(RESIZE_COLUMNS_ACTION) => MOST_WIDTHS,
            _ => MOST_VALUE,
        };
        let value = match chosen(event, most) {
            Ok(value) => value,
            Err(error) => return Box::pin(ready(Err(error))),
        };
        let (action, key) = match requested(event) {
            Ok(Some(requested)) => requested,
            Ok(None) => {
                let error = Error::new(
                    ErrorKind::NotFound,
                    format!("the table takes no `{}` events", event.name()),
                );
                return Box::pin(ready(Err(error)));
            }
            Err(error) => return Box::pin(ready(Err(error))),
        };
        Box::pin(async move { self.act(&action, key.as_deref(), value.as_deref(), state, cx).await })
    }

    /// Hears the rows a handler gives the table again (#660).
    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        announcement
            .hear(|again: &RowsAgain<R>, state: &mut S, cx: &mut EventContext<'_>| self.given_again(again, state, cx));
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        self.resource_within(name, params, state, cx, Some(cx.page_context()))
    }

    /// Gives the widgets inside it its own look, if it has one (#301).
    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        self.look.provide(state, given);
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.look.head(state, head);
        if !self.navigating.choices.is_empty() {
            crate::dropdown::styles(head);
        }
        head.script(modules::DATA_TABLE_JS.url());
        for style in styles() {
            head.style(style.url());
        }
        if !self.confirmations.is_empty() {
            head.style(assets::FLOATING_PANEL_CSS.url());
        }
        if self.navigating.height.is_some() {
            crate::scrollbar::styles(head);
        }
        if self.search.is_some() {
            head.style(crud::navigation_search_style().url());
        }
        let (mut bars, mut least) = (false, false);
        self.columns.each_child(&mut |_, column| {
            bars |= column.bar().is_some();
            least |= column.least_width().is_some();
        });
        if bars {
            head.style(assets::PROGRESS_BAR_CSS.url());
        }
        let arranged = self.arranging.moving || self.arranging.resizing.is_some();
        if arranged || least {
            head.script(modules::COLUMNS_JS.url());
        }
        if arranged {
            head.style(assets::MOVABLE_COLUMNS_CSS.url());
            head.style(assets::RESIZABLE_COLUMNS_CSS.url());
        }
        Ok(())
    }
}

/// The table's style sheets, which its head asks for: what a page asks for that draws Bails' own table in its classes.
pub fn styles() -> [&'static bails::asset::Asset; 4] {
    [
        &assets::THEMES_CSS,
        &assets::LOOK_CSS,
        &assets::DATA_TABLE_CSS,
        &assets::SERVER_DATA_TABLE_CSS,
    ]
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
    use bails::Params;

    use super::*;

    #[derive(Clone, serde::Serialize)]
    struct Order {
        id: u32,
    }

    impl bails::Keyed for Order {
        type Key = u32;

        fn key(&self) -> u32 {
            self.id
        }
    }

    struct Shown {
        orders: TableState,
    }

    struct Rows {
        orders: TableData<Order>,
    }

    type View = bails::Loaded<Shown, Rows>;

    #[test]
    #[allow(deprecated)]
    fn a_topic_given_as_text_is_the_typed_one() {
        const ORDERS: TopicOf<RowsPush> = TopicOf::new("orders");

        let table = || {
            AntiliaTable::new(bails::InState(bails::lens!(Shown => orders)), |page: &View| {
                &page.data().orders
            })
        };
        let topic = Some(Topic::new("orders"));
        assert_eq!(table().pushed_rows("orders").pushed, topic);
        assert_eq!(table().rows_topic(ORDERS).pushed, topic);
        assert_eq!(table().rows_topic(Topic::parse("orders").unwrap()).pushed, topic);
    }

    #[test]
    fn the_events_of_links_hold_their_action_and_key() {
        assert_eq!(link_event("pa", Some("12")), "action-7061-3132");
        assert_eq!(link_event("_bails-next", None), "action-5f6261696c732d6e657874");
        assert_eq!(link_event("x", Some("a b.é")), "action-78-6120622ec3a9");
        for (action, key) in [("pa", Some("12")), ("_bails-sort:name", None), ("x", Some("a-b"))] {
            let event = Event::new(link_event(action, key), Params::default());
            assert_eq!(
                requested(&event).unwrap(),
                Some((action.to_owned(), key.map(str::to_owned)))
            );
        }
        assert_eq!(requested(&Event::new("other", Params::default())).unwrap(), None);
        assert_eq!(requested(&Event::new("actions-31", Params::default())).unwrap(), None);
        for malformed in [
            "action-",
            "action-313",
            "action-zz",
            "action-+f",
            "action-ff",
            "action-31-32-33",
            "action-31-3",
        ] {
            let error = requested(&Event::new(malformed, Params::default())).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::BadRequest, "{malformed}");
        }
    }
}
