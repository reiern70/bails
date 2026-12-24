//! What a table keeps in its page's state, and the page of rows loaded for it in each request.

use serde::{Deserialize, Serialize};

use crate::data::{DataProvider, Query, Sort};
use crate::path::key_search;
use crate::{ComponentPath, Keyed, PageContext, Result};

/// What a [`DataTable`](super::DataTable) keeps in its page's state between requests: the page it shows, the order of
/// its rows and its filter. Never its rows, which its provider reads for each request (#29).
///
/// The page's state holds it, and the table reaches it through a lens: `lens!(Orders => table)`. The table's own
/// links change it: a header sorts the rows from the first page, the navigator turns the pages. The filter is the
/// application's, and the fields of a filter row write into it through lenses, `lens!(Orders => table.filter.name)`;
/// a new filter starts from the first page, which [`set_filter`](Self::set_filter) and the filter row's buttons see to.
///
/// The data table of a widgets crate keeps its page, sort and filter in one too, with its selected
/// rows, so a page shows the same state in either table. Each sorts by its own columns' keys, so the state may keep a
/// key that only the other's columns have: the provider gets it as it is ([`DataProvider::rows`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableState<F = ()> {
    page: u64,
    sort: Option<Sort>,
    /// What keeps rows out: a text to search for, a struct of several fields; `()` for no filter.
    pub filter: F,
}

impl<F> TableState<F> {
    /// A table on its first page, in its provider's own order, with `filter`.
    pub fn new(filter: F) -> Self {
        Self {
            page: 0,
            sort: None,
            filter,
        }
    }

    /// The page asked for, counting from 0. It may be past the last page, when rows went since; the table then shows
    /// the last one ([`TableRows::page`]).
    pub fn page(&self) -> u64 {
        self.page
    }

    /// Shows page `page`, counting from 0.
    pub fn set_page(&mut self, page: u64) {
        self.page = page;
    }

    /// The page shown of `count` rows, `per_page` a page (at least one), counting from 0: the one asked for, or the
    /// [last](last_page) when that is past it, as when rows went since.
    pub fn page_shown(&self, count: u64, per_page: u64) -> u64 {
        self.page.min(last_page(count, per_page))
    }

    /// The order of the rows; `None` for the provider's own.
    pub fn sort(&self) -> Option<&Sort> {
        self.sort.as_ref()
    }

    /// Sorts the rows by `sort`, from the first page. Its key reaches the provider as it is ([`DataProvider::rows`]),
    /// so it is one the code knows, as a column's: never one the browser sent, unchecked.
    pub fn set_sort(&mut self, sort: Option<Sort>) {
        self.sort = sort;
        self.page = 0;
    }

    /// Sorts the rows as a click on the header of the column sorted by `key` does: up by `key`, or the other way when
    /// they are sorted by `key` already; from the first page. As for [`set_sort`](Self::set_sort), `key` is one the
    /// code knows.
    pub fn sort_by(&mut self, key: &str) {
        self.set_sort(Some(Sort::toggled(self.sort.as_ref(), key)));
    }

    /// What keeps rows out.
    pub fn filter(&self) -> &F {
        &self.filter
    }

    /// Keeps the rows out that `filter` keeps out, from the first page.
    pub fn set_filter(&mut self, filter: F) {
        self.filter = filter;
        self.page = 0;
    }
}

/// The last page of `count` rows, `per_page` a page (at least one), counting from 0; 0 when there are none. A table
/// never shows a page after it.
pub fn last_page(count: u64, per_page: u64) -> u64 {
    count.saturating_sub(1) / per_page.max(1)
}

/// The page of rows a [`DataTable`](super::DataTable) shows, loaded for one request, with how many rows its filter
/// keeps: what a page's [`load`](crate::DataPage::load) reads with [`TableRows::load`], and keeps in its data, never in
/// its state.
///
/// ```
/// use bails::data::{DataProvider, Query};
/// use bails::table::{TableRows, TableState};
/// use bails::{DataPage, Component, Keyed, Loaded, PageContext, Result};
/// use serde::{Deserialize, Serialize};
///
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
/// #[derive(Default, Serialize, Deserialize)]
/// struct Shown {
///     orders: TableState,
/// }
///
/// struct Data {
///     orders: TableRows<Order>,
/// }
///
/// struct OrdersPage;
///
/// impl DataPage for OrdersPage {
///     type Params = ();
///     type State = Shown;
///     type Data = Data;
///
///     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
///         Ok(Shown::default())
///     }
///
///     async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
///         Ok(Data { orders: TableRows::load(&Orders, &shown.orders, 20, cx).await? })
///     }
///     # fn build(_: &Loaded<Shown, Data>) -> Box<dyn Component<Loaded<Shown, Data>>> { unimplemented!() }
/// }
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableRows<R> {
    rows: Vec<R>,
    count: u64,
    page: u64,
    per_page: u64,
}

impl<R> Default for TableRows<R> {
    /// No rows at all: a table that shows "no records".
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            count: 0,
            page: 0,
            per_page: 1,
        }
    }
}

impl<R: Keyed> TableRows<R> {
    /// Reads the page of rows `table` asks for from `provider`, `per_page` rows a page (at least one): how many rows
    /// its filter keeps, then those of its page, in its sort, whose key the provider gets as the state keeps it
    /// ([`DataProvider::rows`]). A page past the last one reads the last one, so a table whose rows went since shows
    /// what is left.
    pub async fn load<P>(
        provider: &P,
        table: &TableState<P::Filter>,
        per_page: u64,
        cx: &PageContext<'_>,
    ) -> Result<Self>
    where
        P: DataProvider<Row = R>,
    {
        let per_page = per_page.max(1);
        let count = provider.count(&table.filter, cx).await?;
        let page = table.page_shown(count, per_page);
        let rows = if count == 0 {
            Vec::new()
        } else {
            let query = Query::new(page.saturating_mul(per_page), per_page, table.sort(), &table.filter);
            provider.rows(&query, cx).await?
        };
        Ok(Self {
            rows,
            count,
            page,
            per_page,
        })
    }

    /// What an event sent to `target` needs of the page of rows before its handler runs, for
    /// [`DataPage::load_for_event`](crate::DataPage::load_for_event) (#1655), `path` being the path of the
    /// [`DataTable`](super::DataTable) that shows them: nothing for a header's link, how many rows there are for the
    /// navigator's. `None` for any other component, in the table or not, whose handler may read the rows: they are to
    /// be loaded, as [`load`](Self::load) does.
    pub async fn load_for_event<P>(
        provider: &P,
        table: &TableState<P::Filter>,
        per_page: u64,
        path: &str,
        target: &ComponentPath,
        cx: &PageContext<'_>,
    ) -> Result<Option<Self>>
    where
        P: DataProvider<Row = R>,
    {
        let per_page = per_page.max(1);
        let count = match needs(path, target) {
            Needs::Nothing => 0,
            Needs::Count => provider.count(&table.filter, cx).await?,
            Needs::Rows => return Ok(None),
        };
        let page = table.page_shown(count, per_page);
        Ok(Some(Self::new(Vec::new(), count, page, per_page)))
    }

    /// The rows of `page`, counting from 0, of `count` rows the filter keeps, `per_page` a page: what
    /// [`load`](Self::load) reads, for a table whose rows are at hand, and for tests.
    pub fn new(rows: Vec<R>, count: u64, page: u64, per_page: u64) -> Self {
        Self {
            rows,
            count,
            page,
            per_page: per_page.max(1),
        }
    }

    /// The row of the page whose key shows as `key`: how an event finds the row it was sent for, among those the
    /// page loaded for the state, never from the key alone.
    pub fn find(&self, key: &str) -> Option<&R> {
        let finds = key_search::<R::Key>(key);
        self.rows.iter().find(|row| finds(&row.key()))
    }
}

impl<R> TableRows<R> {
    /// The rows of the page shown.
    pub fn rows(&self) -> &[R] {
        &self.rows
    }

    /// How many rows the filter keeps, on every page.
    pub fn count(&self) -> u64 {
        self.count
    }

    /// The page shown, counting from 0: the one the state asks for, or the last one when that is past it.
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

    /// The place of the page's first row among all those the filter keeps, counting from 0.
    pub fn first(&self) -> u64 {
        self.page.saturating_mul(self.per_page)
    }
}

/// What the handler of a component needs of a table's rows.
#[derive(Debug, PartialEq, Eq)]
enum Needs {
    Nothing,
    /// How many there are.
    Count,
    Rows,
}

/// What the component at `target` needs of the rows of the [`DataTable`](super::DataTable) at `table`.
fn needs(table: &str, target: &ComponentPath) -> Needs {
    let Some(inside) = target
        .as_str()
        .strip_prefix(table)
        .and_then(|rest| rest.strip_prefix(':'))
    else {
        return Needs::Rows;
    };
    let mut segments = inside.split(':');
    if !matches!(segments.next(), Some("top" | "bottom")) {
        return Needs::Rows;
    }
    match segments.next() {
        Some("navigation") => Needs::Count,
        // A header's own link, not a component the application put in it.
        Some("headers") if segments.next().is_some() && segments.next().is_none() => Needs::Nothing,
        // A filter's button submits the form the table sits in, whose fields may be in the rows.
        _ => Needs::Rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_table_s_own_links_do_without_its_rows() {
        let needs = |target: &str| needs("shop:orders", &ComponentPath::parse(target).unwrap());
        assert_eq!(needs("shop:orders:top:headers:name"), Needs::Nothing);
        assert_eq!(needs("shop:orders:bottom:navigation:next"), Needs::Count);
        assert_eq!(needs("shop:orders:top:navigation:pages:3:page"), Needs::Count);
        for target in [
            "shop",
            "shop:orders",
            "shop:orders2:top:headers:name",
            "shop:orders:rows:7:cells:edit",
            "shop:orders:top:headers",
            "shop:orders:top:headers:name:title",
            "shop:orders:top:filters:name:go",
            "shop:orders:top:toolbar0:navigation",
            "other:top:headers:name",
        ] {
            assert_eq!(needs(target), Needs::Rows, "{target}");
        }
    }

    #[test]
    fn a_new_sort_or_filter_starts_over_from_the_first_page() {
        let mut state = TableState::new(String::new());
        state.set_page(3);
        state.sort_by("name");
        assert_eq!(state.page(), 0);
        assert_eq!(state.sort(), Some(&Sort::ascending("name")));

        state.set_page(3);
        state.sort_by("name");
        assert_eq!(state.sort(), Some(&Sort::descending("name")));

        state.set_page(3);
        state.set_filter("Ana".into());
        assert_eq!((state.page(), state.filter.as_str()), (0, "Ana"));
        assert_eq!(state.sort(), Some(&Sort::descending("name")), "the sort stays");
    }

    #[test]
    fn the_page_shown_is_never_past_the_last() {
        assert_eq!((last_page(0, 10), last_page(10, 10), last_page(11, 10)), (0, 0, 1));
        assert_eq!(last_page(5, 0), 4, "a page shows one row at least");

        let mut state = TableState::<()>::default();
        state.set_page(7);
        assert_eq!(state.page_shown(1000, 10), 7);
        assert_eq!(state.page_shown(41, 10), 4, "rows went since: the last page");
        assert_eq!(state.page_shown(0, 10), 0, "no rows: the first page");
        assert_eq!(state.page(), 7, "the state keeps the page asked for");
    }

    #[test]
    fn the_rows_tell_their_pages() {
        #[derive(Debug, PartialEq)]
        struct Row(u32);
        impl Keyed for Row {
            type Key = u32;
            fn key(&self) -> u32 {
                self.0
            }
        }

        let rows = TableRows::new(vec![Row(21), Row(22)], 22, 2, 10);
        assert_eq!((rows.pages(), rows.first(), rows.page()), (3, 20, 2));
        assert_eq!(rows.find("22"), Some(&Row(22)));
        assert_eq!(rows.find("7"), None, "a row of another page is not found");
        for forged in [
            "+22",
            "022",
            "-22",
            " 22",
            "22 ",
            "2",
            "220",
            "4294967318",
            "\u{662}\u{662}",
        ] {
            assert_eq!(rows.find(forged), None, "{forged:?} is not the text of a key");
        }
        assert_eq!(TableRows::<Row>::default().pages(), 0);
    }
}
