//! The data table of Advanced Widgets (#62): drawn in the browser by `@antilia/core` (`data-table.ts`), its rows read
//! as JSON from the table's own resource, a page at a time, from a [`DataProvider`].
//!
//! An [`AntiliaTable`] keeps what it shows in the page's state, in a [`TableState`] it reaches through a lens: the
//! page shown, the sort, the filter and the selected rows. Its rows are never stored: its provider reads them for
//! each request, and only the page shown.
//!
//! # Rows
//!
//! The table's element is the widget `data-table`, with its options in `data-antilia-options` ([`DataTableConfig`]),
//! whose `dataUrl` is the URL of the table's resource `rows` (#27): `/orders?s=<state token>&r=orders.rows`. A `GET`
//! there answers with [`DataTableData`]: the rows of the page the state shows, the last one when the state's is past
//! it, each with its key, its number, whether it is selected and its data, the row serialized with `serde`; how many
//! rows the filter keeps; and the page. With `more=true` it answers with the rows after those the browser shows, for
//! an infinite table: from `first`, or from the end of the state's page without it.
//!
//! # Actions
//!
//! A click on an element of a row with `data-dt-action="<action>"` sends the table's event `action`, with the fields
//! `action` and `key`, the row's key, to the URL of the table's `data-bails-on-action`. The table finds the row with
//! its provider's [`row`](DataProvider::row), which gives it only when the user may see it, and runs the
//! [action's handler](AntiliaTable::action) with it. A row the provider does not give, or an action that
//! [`RowActions`] leave out of the row or disable on it, is refused. Actions keep the page (#10): the handler adds what
//! to update.
//!
//! The actions whose names start with `_antilia` are the table's own: `_antilia-select` and `_antilia-deselect` select
//! a row and leave it unselected, `_antilia-select-page` and `_antilia-deselect-page` the rows of the page (of an
//! infinite table, the first `shown` rows, a field the browser sends). The selection, one row or many
//! ([`Selection`]), is kept in the [`TableState`].

mod json;
mod state;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::future::ready;
use std::str::FromStr;

use bails::ajax::EVENT_ATTRIBUTE_PREFIX;
use bails::data::{DataProvider, Query};
use bails::{
    Answer, BoxFuture, Component, Error, ErrorKind, Event, EventContext, Keyed, Lens, Markup, PageContext, Params,
    RenderContext, ResourceContext, Result,
};
use serde::Serialize;

use crate::{NAME_ATTRIBUTE, OPTIONS_ATTRIBUTE};

pub use json::{DataTableColumn, DataTableConfig, DataTableData, DataTableRow, Selection};
pub use state::TableState;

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

/// The start of the names of the table's own actions, which the application's may not take.
pub const RESERVED_ACTION_PREFIX: &str = "_antilia";

/// The table's name as a widget: `data-antilia="data-table"`.
pub const NAME: &str = "data-table";

/// The rows a page shows when the table is not told otherwise.
const ROWS_PER_PAGE: u64 = 20;

/// The handler of a row's action.
type ActionHandler<S, R> = dyn Fn(&mut S, &R, &mut EventContext<'_>) + Send + Sync;

/// The actions of the rows, with their names.
type Actions<S, R> = Vec<(Cow<'static, str>, Box<ActionHandler<S, R>>)>;

/// What [`AntiliaTable::row_actions`] asks of each row.
type RowActionsFn<R> = dyn Fn(&R) -> RowActions + Send + Sync;

/// The data table of Advanced Widgets, whose rows `P` gives: see the [module](self).
///
/// ```
/// use bails::data::{DataProvider, Query};
/// use bails::{EventContext, Keyed, PageContext, Result, lens};
/// use bails_widgets::table::{AntiliaTable, RowActions, Selection, TableState};
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Clone, Serialize)]
/// struct Order {
///     id: u32,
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
/// let table = AntiliaTable::new(Orders, lens!(Shown => orders))
///     .rows_per_page(50)
///     .selection(Selection::Many)
///     .action("pay", |shown: &mut Shown, order: &Order, _cx: &mut EventContext<'_>| {
///         shown.paid.push(order.id);
///     })
///     .row_actions(|order: &Order| if order.paid { RowActions::new().hide("pay") } else { RowActions::new() });
/// ```
pub struct AntiliaTable<S, P: DataProvider> {
    provider: P,
    state: Box<dyn Lens<S, Target = TableState<P::Filter>>>,
    rows_per_page: u64,
    selection: Selection,
    infinite: bool,
    actions: Actions<S, P::Row>,
    row_actions: Option<Box<RowActionsFn<P::Row>>>,
}

impl<S: 'static, P: DataProvider> AntiliaTable<S, P> {
    /// A table of the rows `provider` gives, which keeps what it shows in the [`TableState`] that `state` points at;
    /// twenty rows a page, none selectable, and no actions.
    pub fn new(provider: P, state: impl Lens<S, Target = TableState<P::Filter>> + 'static) -> Self {
        Self {
            provider,
            state: Box::new(state),
            rows_per_page: ROWS_PER_PAGE,
            selection: Selection::None,
            infinite: false,
            actions: Vec::new(),
            row_actions: None,
        }
    }
}

impl<S, P: DataProvider> AntiliaTable<S, P> {
    /// Shows `rows` rows a page, at least one; and loads as many more at a time when the table is
    /// [infinite](Self::infinite).
    pub fn rows_per_page(mut self, rows: u64) -> Self {
        self.rows_per_page = rows.max(1);
        self
    }

    /// Lets `selection` rows be selected: none, the default, one at a time, or many.
    pub fn selection(mut self, selection: Selection) -> Self {
        self.selection = selection;
        self
    }

    /// Shows the rows in one list that grows by the next page of them when the user scrolls to its end, instead of a
    /// page at a time.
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
    fn table<'s>(&self, state: &'s S) -> Result<&'s TableState<P::Filter>> {
        self.state.get(state).ok_or_else(missing_state)
    }

    /// The table's state in `state`, to change; an internal error when the lens points at nothing.
    fn table_mut<'s>(&self, state: &'s mut S) -> Result<&'s mut TableState<P::Filter>> {
        self.state.get_mut(state).ok_or_else(missing_state)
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

impl<S, P> AntiliaTable<S, P>
where
    S: Send + Sync,
    P: DataProvider,
    P::Row: Serialize,
    <P::Row as Keyed>::Key: FromStr,
{
    /// The answer of the resource `rows`: see the [module](self).
    async fn rows(&self, params: &Params, state: &S, cx: &ResourceContext<'_>) -> Result<Answer> {
        let table = self.table(state)?;
        let page_cx = cx.page_context();
        let per_page = self.rows_per_page;
        let count = self.provider.count(table.filter(), &page_cx).await?;
        let page = table.page().min(count.saturating_sub(1) / per_page);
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
        let query = Query::new(first, per_page, table.sort(), table.filter());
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
                selected: table.selected().contains(&key),
                key,
                number,
                data: row,
                hidden_actions: hidden,
                disabled_actions: reasons,
            });
        }
        Answer::json(&DataTableData {
            rows: data,
            item_count: Some(count),
            current_page: Some(page),
            top: false,
            footer: None,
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
            self.table_mut(state)?.deselect(&key);
            return Ok(());
        }
        if self.provider.row(&key, cx).await?.is_none() {
            return Ok(());
        }
        let table = self.table_mut(state)?;
        if self.selection == Selection::One {
            table.clear_selection();
        }
        table.select(&key);
        Ok(())
    }

    /// Selects the rows of the page, or leaves them unselected: of an infinite table, the first `shown` rows.
    async fn select_page(&self, select: bool, shown: Option<u64>, state: &mut S, cx: &PageContext<'_>) -> Result<()> {
        if self.selection != Selection::Many {
            return Ok(());
        }
        let table = self.table(state)?;
        let query = if self.infinite {
            Query::new(0, shown.unwrap_or(self.rows_per_page), table.sort(), table.filter())
        } else {
            let first = table.page().saturating_mul(self.rows_per_page);
            Query::new(first, self.rows_per_page, table.sort(), table.filter())
        };
        let rows = self.provider.rows(&query, cx).await?;
        let table = self.table_mut(state)?;
        for row in &rows {
            if select {
                table.select(&row.key());
            } else {
                table.deselect(&row.key());
            }
        }
        Ok(())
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

impl<S, P> Component<S> for AntiliaTable<S, P>
where
    S: Send + Sync,
    P: DataProvider,
    P::Row: Serialize,
    <P::Row as Keyed>::Key: FromStr,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let id = cx.markup_id(markup).ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                format!("an AntiliaTable needs an element of its own, at {}", markup.location()),
            )
        })?;
        let options = DataTableConfig {
            id,
            data_url: Some(cx.resource_url(ROWS_RESOURCE)),
            columns: Vec::new(),
            selection: self.selection,
            infinite: self.infinite,
        };
        let options = serde_json::to_string(&options)
            .map_err(|error| Error::internal("cannot write the table's options", error))?;
        cx.set_attribute(NAME_ATTRIBUTE, NAME);
        cx.set_attribute(OPTIONS_ATTRIBUTE, &options);
        if cx.is_enabled() {
            let url = cx.event_url(ACTION_EVENT);
            cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{ACTION_EVENT}"), &url);
        }
        cx.render_element(markup, &(), state)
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
