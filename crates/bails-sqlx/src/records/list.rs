//! [`SqlList`]: the rows of a view or of a table without a primary key, which a screen only lists (#914).

use std::fmt;
use std::marker::PhantomData;
use std::sync::{Arc, OnceLock};

use bails::Keyed;
use bails::data::filter::Filters;
use bails::data::{DataProvider, FacetAsked, FacetCount, Faceted, GroupedProvider, Grouping, Groups, Query};
use bails::{Error, PageContext, Result};
use sqlx::{Encode, FromRow, Pool, Type};

use super::{
    CountKey, RecordsDialect, RecordsSql, Table, Values, bigint, column_name, counted, counted_at_once, failed,
    filtered, found, grouped, holds_text, listed, shares, statement, where_clause,
};
use crate::Dialect;

/// The name a row of a [`SqlList`] reads its place as: its number, from 1, in the list's own order.
pub const PLACE: &str = "bails_place";

/// The name of the rows, numbered, a statement of a [`SqlList`] reads from.
const PLACED: &str = "bails_placed";

/// A [`DataProvider`] of the rows of a view or of a table without a primary key, on SQLite, PostgreSQL or MySQL: it counts,
/// searches, filters, sorts and pages them as [`SqlCrud`](super::SqlCrud) does, by the [`Table`]'s searched columns,
/// sorts and filters, and never writes. The table's key, version and written columns are not used.
///
/// A row has no key of its own, so it is keyed by its place: its number, from 1, when all the rows are in the order
/// of the columns [`placed_by`](Self::placed_by) names, whatever the filter and the sort shown. The record reads it
/// from the column [`PLACE`] with its other columns, and is [`Keyed`] by it. A change of the rows between two requests
/// can move a place to another row, which the list then shows: a key for reading only, never for writing.
///
/// ```sql
/// SELECT COUNT(*) FROM import_log WHERE (CAST(line AS TEXT) LIKE ? ESCAPE '\')
/// SELECT *, CAST(ROW_NUMBER() OVER (ORDER BY read_at, line) + ? AS BIGINT) AS bails_place FROM (SELECT * FROM import_log ORDER BY read_at, line LIMIT ? OFFSET ?) AS bails_placed ORDER BY bails_place ASC
/// SELECT * FROM (SELECT *, CAST(ROW_NUMBER() OVER (ORDER BY read_at, line) AS BIGINT) AS bails_place FROM import_log) AS bails_placed WHERE (CAST(line AS TEXT) LIKE ? ESCAPE '\') ORDER BY line DESC, bails_place ASC LIMIT ? OFFSET ?
/// ```
///
/// All the rows, unsorted, are numbered a page at a time; with a filter or a sort the database numbers them all for each
/// page, which takes seconds with millions of rows. An index on the columns of `placed_by` helps both. Where the rows
/// have a column of whole numbers that tells them apart, [`keyed_by`](Self::keyed_by) numbers none.
///
/// It is cheap to clone: the clones share the pool.
pub struct SqlList<D: Dialect, R> {
    pool: Pool<D::Database>,
    table: Arc<Table>,
    placed_by: Arc<[&'static str]>,
    key: Option<&'static str>,
    listed: Arc<OnceLock<String>>,
    record: PhantomData<fn() -> R>,
}

impl<D: Dialect, R> Clone for SqlList<D, R> {
    fn clone(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            table: self.table.clone(),
            placed_by: self.placed_by.clone(),
            key: self.key,
            listed: self.listed.clone(),
            record: PhantomData,
        }
    }
}

impl<D: Dialect, R> fmt::Debug for SqlList<D, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SqlList")
            .field("table", &self.table)
            .field("placed_by", &self.placed_by)
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

impl<D: Dialect, R> SqlList<D, R> {
    /// The rows of `table` in the database of `pool`, placed in no order of their own until
    /// [`placed_by`](Self::placed_by): then a row's place is the database's, which may change between statements.
    pub fn new(pool: Pool<D::Database>, table: Table) -> Self {
        Self {
            pool,
            table: Arc::new(table),
            placed_by: Arc::new([]),
            key: None,
            listed: Arc::default(),
            record: PhantomData,
        }
    }

    /// The same rows, each placed by its values of `columns`, in this order: the columns whose values tell the rows
    /// apart, all of them if the table has nothing better, as a unique index's.
    ///
    /// # Panics
    ///
    /// When a name is not letters, digits and underscores, starting with a letter or an underscore, nor a quoted name:
    /// a mistake of the code.
    pub fn placed_by(mut self, columns: impl IntoIterator<Item = &'static str>) -> Self {
        self.placed_by = columns.into_iter().map(column_name).collect();
        self
    }

    /// The same rows, each keyed by its value of `column` in place of its number (#1820): a column of whole numbers, no
    /// two the same and none `NULL`, as the id of the orders a view lists. The database tells neither of a view, so the
    /// application answers for both. The rows are in the order of that column, whatever [`placed_by`](Self::placed_by)
    /// names, and the record reads its value as its place, from [`PLACE`].
    ///
    /// No row is numbered then, so a sort and a search take what they take in a table with a key, and a row keeps its
    /// key when others come and go:
    ///
    /// ```sql
    /// SELECT * FROM (SELECT *, CAST(order_id AS BIGINT) AS bails_place FROM order_report) AS bails_placed ORDER BY amount DESC, order_id ASC LIMIT ? OFFSET ?
    /// SELECT * FROM (SELECT *, CAST(order_id AS BIGINT) AS bails_place FROM order_report) AS bails_placed WHERE order_id = ? ORDER BY order_id ASC LIMIT ? OFFSET ?
    /// ```
    ///
    /// # Panics
    ///
    /// As [`placed_by`](Self::placed_by).
    pub fn keyed_by(mut self, column: &'static str) -> Self {
        self.key = Some(column_name(column));
        self
    }

    /// The pool of the database the rows are in.
    pub fn pool(&self) -> &Pool<D::Database> {
        &self.pool
    }
}

impl<D: RecordsDialect, R> SqlList<D, R> {
    /// The order of the places, as a clause, or nothing.
    fn order(&self) -> String {
        if self.placed_by.is_empty() {
            String::new()
        } else {
            format!("ORDER BY {}", self.placed_by.join(", "))
        }
    }

    /// The rows of the table, each with its place, to read from as [`PLACED`].
    fn placed(&self) -> String {
        let place = match self.key {
            Some(key) => D::whole(key),
            None => D::whole(&format!("ROW_NUMBER() OVER ({})", self.order())),
        };
        format!("(SELECT *, {place} AS {PLACE} FROM {}) AS {PLACED}", self.table.name)
    }

    /// The statement that reads a page of all the rows, in their places: a row's is how many the page skips and its
    /// own in the page, so the database numbers no other (#1805). Its parameters are how many rows it skips, how many
    /// it reads, and how many it skips again. It reads the columns `listed`.
    fn page(&self, listed: &str, cx: &PageContext<'_>) -> String {
        let order = self.order();
        let place = D::whole(&format!("ROW_NUMBER() OVER ({order}) + ?"));
        let labels: String = (self.table.labels::<D>(PLACED, cx))
            .map(|label| format!(", {label}"))
            .collect();
        format!(
            "SELECT {listed}, {place} AS {PLACE}{labels} FROM (SELECT * FROM {} {order} LIMIT ? OFFSET ?) AS {PLACED} \
             ORDER BY {PLACE} ASC",
            self.table.name
        )
    }
}

impl<D, R> DataProvider for SqlList<D, R>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: Keyed<Key = i64> + for<'r> FromRow<'r, <D::Database as sqlx::Database>::Row> + Send + Sync + 'static,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    f64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    bool: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    type Row = R;
    type Filter = Filters;

    async fn count(&self, filter: &Filters, cx: &PageContext<'_>) -> Result<u64> {
        let count = async {
            let mut values = Values::new();
            let conditions = filtered::<D>(&self.table, filter, &mut values, cx)?;
            let sql = statement::<D>(&format!(
                "SELECT COUNT(*) FROM {}{}",
                self.table.name,
                where_clause(&conditions)
            ));
            let row = D::Database::fetch_first(&self.pool, sql, values.into_arguments()?)
                .await
                .map_err(failed)?;
            let count = match row {
                Some(row) => D::Database::first_number(&row).map_err(failed)?,
                None => 0,
            };
            Ok(u64::try_from(count).unwrap_or(0))
        };
        cx.counted(CountKey::<D::Database>::new(&self.table, None, filter), count)
            .await
    }

    async fn rows(&self, query: &Query<'_, Filters>, cx: &PageContext<'_>) -> Result<Vec<R>> {
        let listed = listed::<D>(&self.pool, &self.table, &self.listed).await?;
        let with_place = if listed == "*" {
            listed.clone()
        } else {
            format!("{listed}, {PLACE}")
        };
        let placed = self.placed();
        let ties = format!("{} ASC", self.key.unwrap_or(PLACE));
        let sorted = || {
            let sort = query.sort?;
            let column = self.table.sorted_by(&sort.key)?;
            Some((self.table.ordered::<D>(column, cx)?, sort.order))
        };
        let kept = || {
            let mut values = Values::new();
            let conditions = filtered::<D>(&self.table, query.filter, &mut values, cx)?;
            Ok::<_, Error>((conditions, values))
        };
        // Rows that are numbered are all read before.
        if D::finds_first() && self.key.is_some() && holds_text(query.filter) {
            let (conditions, values) = kept()?;
            let found = found::<D, R>(
                &self.pool,
                &self.table,
                &placed,
                &with_place,
                &conditions,
                values,
                query,
                sorted(),
                &ties,
                cx,
            );
            if let Some(rows) = found.await? {
                return Ok(rows);
            }
        }
        let (conditions, mut values) = kept()?;
        let sort = sorted();
        let (first, count) = (bigint(query.first), bigint(query.count));
        let sql = if self.key.is_none() && conditions.is_empty() && sort.is_none() {
            values.add(first).add(count).add(first);
            self.page(&listed, cx)
        } else {
            values.add(count).add(first);
            (self.table).page::<D>(&placed, &with_place, &conditions, sort, &ties, false, cx)
        };
        let rows = D::Database::fetch_all(&self.pool, statement::<D>(&sql), values.into_arguments()?)
            .await
            .map_err(failed)?;
        rows.iter().map(|row| R::from_row(row).map_err(failed)).collect()
    }

    async fn row(&self, place: &i64, cx: &PageContext<'_>) -> Result<Option<R>> {
        let mut values = Values::new();
        let sql = match self.key {
            Some(key) => {
                values.add(*place).add(1_i64).add(0_i64);
                let conditions = [format!("{key} = ?")];
                (self.table).page::<D>(&self.placed(), "*", &conditions, None, &format!("{key} ASC"), false, cx)
            }
            None => {
                let first = place.saturating_sub(1);
                if first < 0 {
                    return Ok(None);
                }
                values.add(first).add(1_i64).add(first);
                self.page("*", cx)
            }
        };
        let row = D::Database::fetch_first(&self.pool, statement::<D>(&sql), values.into_arguments()?)
            .await
            .map_err(failed)?;
        row.map(|row| R::from_row(&row).map_err(failed)).transpose()
    }
}

impl<D, R> Faceted for SqlList<D, R>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: Keyed<Key = i64> + for<'r> FromRow<'r, <D::Database as sqlx::Database>::Row> + Send + Sync + 'static,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    f64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    bool: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    /// One query, as [`SqlCrud`](super::SqlCrud)'s: the values of the column among the first `rows` rows, and one
    /// more, grouped and counted.
    async fn facet(
        &self,
        key: &str,
        filter: &Filters,
        max: usize,
        rows: usize,
        cx: &PageContext<'_>,
    ) -> Result<Vec<FacetCount>> {
        let mut values = Values::new();
        let conditions = filtered::<D>(&self.table, filter, &mut values, cx)?;
        counted::<D>(&self.pool, &self.table, key, conditions, values, "", max, rows, cx).await
    }

    /// The same query, which keeps the values whose text, or the label of their reference, holds `term`.
    async fn facet_matching(
        &self,
        key: &str,
        filter: &Filters,
        term: &str,
        max: usize,
        rows: usize,
        cx: &PageContext<'_>,
    ) -> Result<Vec<FacetCount>> {
        let mut values = Values::new();
        let conditions = filtered::<D>(&self.table, filter, &mut values, cx)?;
        counted::<D>(&self.pool, &self.table, key, conditions, values, term, max, rows, cx).await
    }

    /// One query for all of them, as [`SqlCrud`](super::SqlCrud)'s.
    async fn facets_at_once(
        &self,
        asked: &[FacetAsked<'_>],
        filter: &Filters,
        cx: &PageContext<'_>,
    ) -> Result<Option<Vec<Vec<FacetCount>>>> {
        if !shares::<D>(asked, filter) {
            return Ok(None);
        }
        let mut values = Values::new();
        let conditions = filtered::<D>(&self.table, filter, &mut values, cx)?;
        counted_at_once::<D>(&self.pool, &self.table, asked, &conditions, values, cx).await
    }
}

impl<D, R> GroupedProvider for SqlList<D, R>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: Keyed<Key = i64> + for<'r> FromRow<'r, <D::Database as sqlx::Database>::Row> + Send + Sync + 'static,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    f64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    bool: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    /// Groups as [`SqlCrud`](super::SqlCrud) does, by a column the table filters by.
    async fn groups(&self, filter: &Filters, grouping: &Grouping, cx: &PageContext<'_>) -> Result<Groups> {
        let mut values = Values::new();
        let conditions = filtered::<D>(&self.table, filter, &mut values, cx)?;
        grouped::<D>(&self.pool, &self.table, conditions, values, grouping, cx).await
    }
}
