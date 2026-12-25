//! [`SqlList`]: the rows of a view or of a table without a primary key, which a screen only lists (#914).

use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use bails::Keyed;
use bails::data::filter::Filters;
use bails::data::{DataProvider, FacetCount, Faceted, GroupedProvider, Grouping, Groups, Query, SortOrder};
use bails::{PageContext, Result};
use sqlx::{Encode, FromRow, Pool, Type};

use super::{
    RecordsDialect, RecordsSql, Table, Values, bigint, column_name, counted, failed, filtered, grouped, statement,
    where_clause,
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
/// SELECT * FROM (SELECT *, CAST(ROW_NUMBER() OVER (ORDER BY read_at, line) AS BIGINT) AS bails_place FROM import_log) AS bails_placed WHERE (CAST(line AS TEXT) LIKE ? ESCAPE '\') ORDER BY line DESC, bails_place ASC LIMIT ? OFFSET ?
/// SELECT * FROM (SELECT *, CAST(ROW_NUMBER() OVER (ORDER BY read_at, line) AS BIGINT) AS bails_place FROM import_log) AS bails_placed WHERE bails_place = ?
/// ```
///
/// It is cheap to clone: the clones share the pool.
pub struct SqlList<D: Dialect, R> {
    pool: Pool<D::Database>,
    table: Arc<Table>,
    placed_by: Arc<[&'static str]>,
    record: PhantomData<fn() -> R>,
}

impl<D: Dialect, R> Clone for SqlList<D, R> {
    fn clone(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            table: self.table.clone(),
            placed_by: self.placed_by.clone(),
            record: PhantomData,
        }
    }
}

impl<D: Dialect, R> fmt::Debug for SqlList<D, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SqlList")
            .field("table", &self.table)
            .field("placed_by", &self.placed_by)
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

    /// The pool of the database the rows are in.
    pub fn pool(&self) -> &Pool<D::Database> {
        &self.pool
    }
}

impl<D: RecordsDialect, R> SqlList<D, R> {
    /// The rows of the table, each with its place, to read from as [`PLACED`].
    fn placed(&self, cx: &PageContext<'_>) -> String {
        let order = if self.placed_by.is_empty() {
            String::new()
        } else {
            format!("ORDER BY {}", self.placed_by.join(", "))
        };
        let mut selected = vec![
            "*".to_owned(),
            format!("{} AS {PLACE}", D::whole(&format!("ROW_NUMBER() OVER ({order})"))),
        ];
        selected.extend(self.table.labels::<D>(cx));
        format!("(SELECT {} FROM {}) AS {PLACED}", selected.join(", "), self.table.name)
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

    async fn count(&self, filter: &Filters, _cx: &PageContext<'_>) -> Result<u64> {
        let mut values = Values::new();
        let conditions = filtered::<D>(&self.table, filter, &mut values)?;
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
    }

    async fn rows(&self, query: &Query<'_, Filters>, cx: &PageContext<'_>) -> Result<Vec<R>> {
        let mut values = Values::new();
        let conditions = filtered::<D>(&self.table, query.filter, &mut values)?;
        let order = match query
            .sort
            .and_then(|sort| Some((self.table.sorted_by(&sort.key)?, sort.order)))
        {
            Some((column, SortOrder::Ascending)) => format!("{column} ASC, {PLACE} ASC"),
            Some((column, SortOrder::Descending)) => format!("{column} DESC, {PLACE} ASC"),
            None => format!("{PLACE} ASC"),
        };
        values.add(bigint(query.count)).add(bigint(query.first));
        let sql = statement::<D>(&format!(
            "SELECT * FROM {}{} ORDER BY {order} LIMIT ? OFFSET ?",
            self.placed(cx),
            where_clause(&conditions)
        ));
        let rows = D::Database::fetch_all(&self.pool, sql, values.into_arguments()?)
            .await
            .map_err(failed)?;
        rows.iter().map(|row| R::from_row(row).map_err(failed)).collect()
    }

    async fn row(&self, place: &i64, cx: &PageContext<'_>) -> Result<Option<R>> {
        let mut values = Values::new();
        values.add(*place);
        let sql = statement::<D>(&format!("SELECT * FROM {} WHERE {PLACE} = ?", self.placed(cx)));
        let row = D::Database::fetch_first(&self.pool, sql, values.into_arguments()?)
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
        let conditions = filtered::<D>(&self.table, filter, &mut values)?;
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
        let conditions = filtered::<D>(&self.table, filter, &mut values)?;
        counted::<D>(&self.pool, &self.table, key, conditions, values, term, max, rows, cx).await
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
        let conditions = filtered::<D>(&self.table, filter, &mut values)?;
        grouped::<D>(&self.pool, &self.table, conditions, values, grouping, cx).await
    }
}
