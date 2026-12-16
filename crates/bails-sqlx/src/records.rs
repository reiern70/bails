//! Records in one table of a SQL database (#155, #456): [`SqlCrud`], the [`CrudProvider`] of a screen that lists,
//! searches, creates, edits and deletes them, such as the CRUD panel of a widgets crate, on SQLite or PostgreSQL.
//!
//! The application describes its table once, in a [`Table`]: its name, its key and version columns, the columns an
//! insert and an update write, those a search looks in, and the columns each sort key orders by. Every name is a
//! `&'static str` of the application's code, checked to be letters, digits and underscores: no name ever comes from a
//! request. Every value is bound as a parameter, the search's text, the key, the version, the page's limit and offset
//! and the scope's value among them, so no statement is built from what a user typed.
//!
//! The record type reads itself from a row with `sqlx`'s [`FromRow`], and gives the values of the columns it writes
//! with [`TableRecord::bind`], in the order the [`Table`] names them.
//!
//! ```
//! # #[cfg(feature = "sqlite")]
//! # mod example {
//! use bails::data::Identifiable;
//! use bails_sqlx::records::{SqlCrud, Table, TableRecord, Values};
//! use bails_sqlx::sqlx::sqlite::SqlitePool;
//! use bails_sqlx::sqlx::{FromRow, Row, Sqlite, sqlite::SqliteRow};
//!
//! /// A note: `CREATE TABLE note (id INTEGER PRIMARY KEY, version BIGINT NOT NULL, owner BIGINT NOT NULL,
//! /// text TEXT NOT NULL)`.
//! #[derive(Clone, Default)]
//! struct Note {
//!     id: i64,
//!     text: String,
//! }
//!
//! impl Identifiable for Note {
//!     type Id = i64;
//!
//!     fn id(&self) -> Option<i64> {
//!         (self.id != 0).then_some(self.id)
//!     }
//! }
//!
//! impl FromRow<'_, SqliteRow> for Note {
//!     fn from_row(row: &SqliteRow) -> Result<Self, bails_sqlx::sqlx::Error> {
//!         Ok(Self { id: row.try_get("id")?, text: row.try_get("text")? })
//!     }
//! }
//!
//! impl TableRecord<Sqlite> for Note {
//!     fn bind<'q>(&'q self, values: &mut Values<'q, Sqlite>) {
//!         values.add(self.text.as_str());
//!     }
//! }
//!
//! /// The user of a request, which the application puts into its extensions.
//! #[derive(Clone, Copy)]
//! struct User(i64);
//!
//! fn notes(pool: SqlitePool) -> SqlCrud<bails_sqlx::Sqlite, Note> {
//!     let table = Table::new("note").columns(["text"]).searched(["text"]).sort("text", "text");
//!     SqlCrud::new(pool, table).scope("owner", |cx| {
//!         cx.extension::<User>()
//!             .map(|user| user.0)
//!             .ok_or_else(|| bails::Error::new(bails::ErrorKind::Forbidden, "nobody is logged in"))
//!     })
//! }
//! # }
//! ```
//!
//! # Statements
//!
//! On a table `note` whose key is `id`, version `version`, written column `text`, searched column `text`, and scope
//! `owner`, as on SQLite (PostgreSQL numbers its parameters, `$1`, and searches with `ILIKE`):
//!
//! ```sql
//! SELECT COUNT(*) FROM note WHERE owner = ? AND (CAST(text AS TEXT) LIKE ? ESCAPE '\')
//! SELECT * FROM note WHERE owner = ? AND (CAST(text AS TEXT) LIKE ? ESCAPE '\') ORDER BY text DESC, id ASC LIMIT ? OFFSET ?
//! SELECT * FROM note WHERE id = ? AND owner = ?
//! INSERT INTO note (text, version, owner) VALUES (?, 1, ?) RETURNING id
//! UPDATE note SET text = ?, version = version + 1 WHERE id = ? AND owner = ? AND version = ?
//! DELETE FROM note WHERE id = ? AND owner = ? AND version = ?
//! ```
//!
//! An update that changed no row is [`Saved::Stale`]. A delete that changed none counts the records with its key, in
//! the scope: there is none, the record is [`Written::Gone`]; there is one, it is [`Written::Changed`]. The search keeps the records any of whose searched
//! columns hold the text the user typed, trimmed, whatever its case (on SQLite, the case of ASCII letters), its `%`,
//! `_` and `\` taken as they are; an empty text keeps them all. A sort by a key the [`Table`] does not name keeps
//! the order of the keys; ties of a sort are in the order of the keys too, so the pages do not overlap.
//!
//! # Tables without a version
//!
//! A table of a database the application did not design, without a version column, is [`Table::without_version`].
//! On PostgreSQL, the system column `xmin`, which each write of a row changes, is its version:
//!
//! ```sql
//! SELECT *, CAST(CAST(xmin AS TEXT) AS BIGINT) AS bails_version FROM note WHERE id = $1 AND owner = $2
//! UPDATE note SET text = $1 WHERE id = $2 AND owner = $3 AND CAST(CAST(xmin AS TEXT) AS BIGINT) = $4
//! ```
//!
//! Elsewhere the version is a hash of the values of the columns the records write, as text, and an update or a delete
//! reads them again, checks their hash, and writes only where they are still those values:
//!
//! ```sql
//! SELECT *, CAST(text AS TEXT) AS bails_value_0 FROM note WHERE id = ? AND owner = ?
//! SELECT id, CAST(text AS TEXT) AS bails_value_0 FROM note WHERE id = ? AND owner = ?
//! UPDATE note SET text = ? WHERE id = ? AND owner = ? AND CAST(text AS TEXT) IS ?
//! ```
//!
//! A write that leaves those values as they were is not seen there: only a change of them makes a record stale.
//!
//! The records' filter is [`Filters`]: with the search, a [`Criterion`] for each column [`Table::filter`] names, its
//! values bound as parameters; a criterion of another key, or not of its column's [`Filtered`] kind, is a bad request.

use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use bails::data::filter::{Criterion, Filters, Number};
use bails::data::{CrudProvider, DataProvider, Identifiable, Query, Saved, SortOrder, Versioned, Written};
use bails::{BoxFuture, Error, ErrorKind, PageContext, Result};
use sqlx::error::BoxDynError;
use sqlx::{Arguments, Database, Decode, Encode, FromRow, Pool, Row, Type};

use crate::{Dialect, checked, numbered};

/// What sets one SQL database apart from another for [`SqlCrud`], beyond its [`Dialect`]: how a search finds a text.
pub trait RecordsDialect: Dialect {
    /// The condition that the text of `column` holds the pattern bound at `parameter`, whatever its case, with `\`
    /// escaping `%`, `_` and itself.
    fn holds(column: &str, parameter: &str) -> String;

    /// The condition that `left` is the value bound at `parameter`, both `NULL` included.
    fn same(left: &str, parameter: &str) -> String;

    /// The version of a row of a table without a version column, if the database keeps one, as a `BIGINT`.
    fn row_version() -> Option<&'static str>;

    /// The day bound at `parameter`, as `YYYY-MM-DD`, to compare with a date or a moment.
    fn day(parameter: &str) -> String;

    /// The day after the one bound at `parameter`, as `YYYY-MM-DD`, to compare with a date or a moment.
    fn day_after(parameter: &str) -> String;
}

#[cfg(feature = "sqlite")]
impl RecordsDialect for crate::Sqlite {
    /// SQLite's `LIKE` ignores the case of ASCII letters.
    fn holds(column: &str, parameter: &str) -> String {
        format!("CAST({column} AS TEXT) LIKE {parameter} ESCAPE '\\'")
    }

    fn same(left: &str, parameter: &str) -> String {
        format!("{left} IS {parameter}")
    }

    fn row_version() -> Option<&'static str> {
        None
    }

    /// SQLite keeps dates and moments as texts that sort as they follow each other.
    fn day(parameter: &str) -> String {
        format!("date({parameter})")
    }

    fn day_after(parameter: &str) -> String {
        format!("date({parameter}, '+1 day')")
    }
}

#[cfg(feature = "postgres")]
impl RecordsDialect for crate::Postgres {
    fn holds(column: &str, parameter: &str) -> String {
        format!("CAST({column} AS TEXT) ILIKE {parameter} ESCAPE '\\'")
    }

    fn same(left: &str, parameter: &str) -> String {
        format!("{left} IS NOT DISTINCT FROM {parameter}")
    }

    /// `xmin`, the transaction that wrote the row, which each update changes.
    fn row_version() -> Option<&'static str> {
        Some("CAST(CAST(xmin AS TEXT) AS BIGINT)")
    }

    fn day(parameter: &str) -> String {
        format!("CAST({parameter} AS DATE)")
    }

    fn day_after(parameter: &str) -> String {
        format!("(CAST({parameter} AS DATE) + 1)")
    }
}

/// What a column a [`Table`] filters by holds, which says the [`Criterion`] it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filtered {
    /// A text: [`Criterion::Contains`].
    Text,
    /// A number: [`Criterion::Between`].
    Number,
    /// A date or a moment: [`Criterion::Dates`].
    Date,
    /// One of a few values, such as an enum's: [`Criterion::AnyOf`], compared as text.
    Values,
    /// Yes or no: [`Criterion::Is`].
    YesNo,
    /// The key of a row of another table: [`Criterion::Refers`], compared as text.
    Reference,
}

impl Filtered {
    /// Whether a column of this kind takes `criterion`.
    fn takes(self, criterion: &Criterion) -> bool {
        matches!(
            (self, criterion),
            (Self::Text, Criterion::Contains(_))
                | (Self::Number, Criterion::Between(..))
                | (Self::Date, Criterion::Dates(..))
                | (Self::Values, Criterion::AnyOf(_))
                | (Self::YesNo, Criterion::Is(_))
                | (Self::Reference, Criterion::Refers(_))
        )
    }
}

/// The table of [`SqlCrud`]: its name and its columns, each a name of the application's code, checked to be
/// letters, digits and underscores, starting with a letter or an underscore.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    name: &'static str,
    key: &'static str,
    version: Option<&'static str>,
    columns: Vec<&'static str>,
    searched: Vec<&'static str>,
    sorts: Vec<(&'static str, &'static str)>,
    filters: Vec<(&'static str, &'static str, Filtered)>,
}

impl Table {
    /// The table `name`, whose key is the column `id`, a number its database gives each new row, and whose version
    /// is the column `version`, a `BIGINT`; no columns written, none searched, no sort.
    ///
    /// # Panics
    ///
    /// When `name` is not letters, digits and underscores, starting with a letter or an underscore: a mistake of the
    /// code. So do the other methods, for the names they take.
    pub fn new(name: &'static str) -> Self {
        Self {
            name: checked(name),
            key: "id",
            version: Some("version"),
            columns: Vec::new(),
            searched: Vec::new(),
            sorts: Vec::new(),
            filters: Vec::new(),
        }
    }

    /// The same table, with its key in the column `column`, whose value its database gives each new row, as an
    /// `INTEGER PRIMARY KEY` of SQLite or an identity column of PostgreSQL.
    pub fn key(mut self, column: &'static str) -> Self {
        self.key = checked(column);
        self
    }

    /// The same table, with the version of its rows in the column `column`, a `BIGINT`.
    pub fn version(mut self, column: &'static str) -> Self {
        self.version = Some(checked(column));
        self
    }

    /// The same table, without a version column, as one of a database the application did not design: on PostgreSQL
    /// the version of a row is its `xmin`; elsewhere a hash of the values of the columns the records write, which an
    /// update or a delete compares with those it finds (see the [module](self)).
    pub fn without_version(mut self) -> Self {
        self.version = None;
        self
    }

    /// The same table, whose inserts and updates write `columns`, in this order, with the values
    /// [`TableRecord::bind`] gives: neither the key, nor the version, nor the scope's column.
    pub fn columns(mut self, columns: impl IntoIterator<Item = &'static str>) -> Self {
        self.columns = columns.into_iter().map(checked).collect();
        self
    }

    /// The same table, whose search looks for the text in `columns`.
    pub fn searched(mut self, columns: impl IntoIterator<Item = &'static str>) -> Self {
        self.searched = columns.into_iter().map(checked).collect();
        self
    }

    /// The same table, sorted by `column` for the sort key `key`, as a sortable column of a table names it. In place
    /// of a column the key had.
    pub fn sort(mut self, key: &'static str, column: &'static str) -> Self {
        let column = checked(column);
        self.sorts.retain(|(other, _)| *other != key);
        self.sorts.push((key, column));
        self
    }

    /// The same table, which filters `column`, holding `kind`, by the criterion keyed `key` of [`Filters`]. In place of
    /// a column the key had.
    pub fn filter(mut self, key: &'static str, column: &'static str, kind: Filtered) -> Self {
        let column = checked(column);
        self.filters.retain(|(other, ..)| *other != key);
        self.filters.push((key, column, kind));
        self
    }

    /// The column the sort key `key` orders by, if the table names one.
    fn sorted_by(&self, key: &str) -> Option<&'static str> {
        self.sorts
            .iter()
            .find(|(other, _)| *other == key)
            .map(|(_, column)| *column)
    }
}

/// The values bound to a statement's parameters, in their order: [`TableRecord::bind`] adds those of the columns it
/// writes.
pub struct Values<'q, DB: Database> {
    arguments: DB::Arguments<'q>,
    error: Option<BoxDynError>,
}

impl<'q, DB: Database> Values<'q, DB> {
    fn new() -> Self {
        Self {
            arguments: DB::Arguments::default(),
            error: None,
        }
    }

    /// Binds `value` to the next parameter.
    pub fn add<T>(&mut self, value: T) -> &mut Self
    where
        T: Encode<'q, DB> + Type<DB> + 'q,
    {
        if self.error.is_none()
            && let Err(error) = self.arguments.add(value)
        {
            self.error = Some(error);
        }
        self
    }

    /// The values, or the error of the first that could not be bound.
    fn into_arguments(self) -> Result<DB::Arguments<'q>> {
        match self.error {
            None => Ok(self.arguments),
            Some(error) => Err(Error::internal("a value could not be bound to a statement", error)),
        }
    }
}

impl<DB: Database> fmt::Debug for Values<'_, DB> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Values").finish_non_exhaustive()
    }
}

/// A record of [`SqlCrud`] on the database `DB`: it reads itself from a row, all its table's columns, with
/// [`FromRow`], and gives the values of the columns its [`Table`] writes.
pub trait TableRecord<DB: Database>: Identifiable + for<'r> FromRow<'r, DB::Row> + Send + Sync {
    /// Adds the values of the columns the [`Table`] writes ([`Table::columns`]), in their order, to `values`.
    fn bind<'q>(&'q self, values: &mut Values<'q, DB>);
}

/// What [`SqlCrud`] ask of a `sqlx` database: run a statement with its values, and read its rows' numbers and keys.
/// SQLite and PostgreSQL are such databases.
pub trait RecordsSql: Database {
    #[doc(hidden)]
    fn fetch_all<'a>(
        pool: &'a Pool<Self>,
        sql: String,
        arguments: Self::Arguments<'a>,
    ) -> BoxFuture<'a, sqlx::Result<Vec<Self::Row>>>;

    /// The first row a statement gives, if it gives one, read to the statement's end (#362): an `INSERT …
    /// RETURNING` whose commit fails is an error, never a key of a row rolled back.
    #[doc(hidden)]
    fn fetch_first<'a>(
        pool: &'a Pool<Self>,
        sql: String,
        arguments: Self::Arguments<'a>,
    ) -> BoxFuture<'a, sqlx::Result<Option<Self::Row>>>;

    #[doc(hidden)]
    fn execute<'a>(
        pool: &'a Pool<Self>,
        sql: String,
        arguments: Self::Arguments<'a>,
    ) -> BoxFuture<'a, sqlx::Result<u64>>;

    #[doc(hidden)]
    fn number(row: &Self::Row, column: &str) -> sqlx::Result<i64>;

    #[doc(hidden)]
    fn first_number(row: &Self::Row) -> sqlx::Result<i64>;

    #[doc(hidden)]
    fn text(row: &Self::Row, column: &str) -> sqlx::Result<Option<String>>;

    #[doc(hidden)]
    fn key<K>(row: &Self::Row, column: &str) -> sqlx::Result<K>
    where
        K: for<'r> Decode<'r, Self> + Type<Self>;
}

/// Implements [`RecordsSql`] for a database whose arguments shorten to the statement's borrow, as SQLite's and
/// PostgreSQL's do, so a statement written for one call runs with values borrowed for longer.
macro_rules! records_sql {
    ($database:ty) => {
        impl RecordsSql for $database {
            fn fetch_all<'a>(
                pool: &'a Pool<Self>,
                sql: String,
                arguments: Self::Arguments<'a>,
            ) -> BoxFuture<'a, sqlx::Result<Vec<Self::Row>>> {
                Box::pin(async move { sqlx::query_with(&sql, arguments).fetch_all(pool).await })
            }

            fn fetch_first<'a>(
                pool: &'a Pool<Self>,
                sql: String,
                arguments: Self::Arguments<'a>,
            ) -> BoxFuture<'a, sqlx::Result<Option<Self::Row>>> {
                // Not `fetch_optional`, which drops what the statement's end brings, as its commit's error.
                Box::pin(async move {
                    let rows = sqlx::query_with(&sql, arguments).fetch_all(pool).await?;
                    Ok(rows.into_iter().next())
                })
            }

            fn execute<'a>(
                pool: &'a Pool<Self>,
                sql: String,
                arguments: Self::Arguments<'a>,
            ) -> BoxFuture<'a, sqlx::Result<u64>> {
                Box::pin(async move {
                    let done = sqlx::query_with(&sql, arguments).execute(pool).await?;
                    Ok(crate::sql::RowsAffected::rows_affected(&done))
                })
            }

            fn number(row: &Self::Row, column: &str) -> sqlx::Result<i64> {
                row.try_get(column)
            }

            fn first_number(row: &Self::Row) -> sqlx::Result<i64> {
                row.try_get(0)
            }

            fn text(row: &Self::Row, column: &str) -> sqlx::Result<Option<String>> {
                row.try_get(column)
            }

            fn key<K>(row: &Self::Row, column: &str) -> sqlx::Result<K>
            where
                K: for<'r> Decode<'r, Self> + Type<Self>,
            {
                row.try_get(column)
            }
        }
    };
}

#[cfg(feature = "sqlite")]
records_sql!(sqlx::Sqlite);

#[cfg(feature = "postgres")]
records_sql!(sqlx::Postgres);

/// Binds the scope's value for a request.
type ScopeValue<DB> = dyn for<'q> Fn(&PageContext<'_>, &mut Values<'q, DB>) -> Result<()> + Send + Sync;

/// The scope of [`SqlCrud`]: a column, and its value for a request.
struct Scope<DB: Database> {
    column: &'static str,
    value: Box<ScopeValue<DB>>,
}

/// A [`CrudProvider`] in one table of a SQL database, on SQLite or PostgreSQL: see the [module](self).
///
/// It is cheap to clone: the clones share the pool.
pub struct SqlCrud<D: Dialect, R> {
    pool: Pool<D::Database>,
    table: Arc<Table>,
    scope: Option<Arc<Scope<D::Database>>>,
    record: PhantomData<fn() -> R>,
}

impl<D: Dialect, R> Clone for SqlCrud<D, R> {
    fn clone(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            table: self.table.clone(),
            scope: self.scope.clone(),
            record: PhantomData,
        }
    }
}

impl<D: Dialect, R> fmt::Debug for SqlCrud<D, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SqlCrud")
            .field("table", &self.table)
            .field("scope", &self.scope.as_ref().map(|scope| scope.column))
            .finish_non_exhaustive()
    }
}

impl<D: Dialect, R> SqlCrud<D, R> {
    /// The records of `table` in the database of `pool`, which every user sees, until a [`scope`](Self::scope).
    pub fn new(pool: Pool<D::Database>, table: Table) -> Self {
        Self {
            pool,
            table: Arc::new(table),
            scope: None,
            record: PhantomData,
        }
    }

    /// The pool of the database the records are in.
    pub fn pool(&self) -> &Pool<D::Database> {
        &self.pool
    }

    /// The same records, kept to those whose column `column` holds the value `value` gives for the request, such as
    /// the id of the tenant or of the user it is made for: every statement binds it, and an insert writes it. An error
    /// of `value` is the method's, as `Forbidden` when nobody is logged in.
    ///
    /// # Panics
    ///
    /// When `column` is not letters, digits and underscores, starting with a letter or an underscore, or is the key,
    /// the version or a column the records write: a mistake of the code.
    pub fn scope<V>(
        mut self,
        column: &'static str,
        value: impl Fn(&PageContext<'_>) -> Result<V> + Send + Sync + 'static,
    ) -> Self
    where
        V: for<'q> Encode<'q, D::Database> + Type<D::Database> + Send + 'static,
    {
        let column = checked(column);
        let table = &self.table;
        assert!(
            column != table.key && Some(column) != table.version && !table.columns.contains(&column),
            "the scope's column `{column}` is the key, the version or a column the records write"
        );
        self.scope = Some(Arc::new(Scope {
            column,
            value: Box::new(move |cx, values| {
                values.add(value(cx)?);
                Ok(())
            }),
        }));
        self
    }
}

impl<D, R> SqlCrud<D, R>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: Identifiable,
{
    /// The conditions of the scope, if there is one, and of `key`, with their values bound into `values`.
    fn conditions<'q>(
        &self,
        key: Option<&'q R::Id>,
        cx: &PageContext<'_>,
        values: &mut Values<'q, D::Database>,
    ) -> Result<Vec<String>>
    where
        R::Id: Encode<'q, D::Database> + Type<D::Database>,
    {
        let mut conditions = Vec::new();
        if let Some(key) = key {
            conditions.push(format!("{} = ?", self.table.key));
            values.add(key);
        }
        if let Some(scope) = &self.scope {
            conditions.push(format!("{} = ?", scope.column));
            (scope.value)(cx, values)?;
        }
        Ok(conditions)
    }

    /// The conditions of `filters`, with their values bound into `values`: the search for their text, if the table
    /// searches, and each criterion.
    ///
    /// # Errors
    ///
    /// A criterion whose key the table does not filter by, or not of the kind of its column: a mistake of the code.
    fn filtered(&self, filters: &Filters, values: &mut Values<'_, D::Database>) -> Result<Vec<String>>
    where
        String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
        i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
        f64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
        bool: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    {
        let mut conditions = Vec::new();
        let text = filters.text();
        if !text.is_empty() && !self.table.searched.is_empty() {
            let pattern = pattern(text);
            let held: Vec<String> = self
                .table
                .searched
                .iter()
                .map(|column| {
                    values.add(pattern.clone());
                    D::holds(column, "?")
                })
                .collect();
            conditions.push(format!("({})", held.join(" OR ")));
        }
        for (key, criterion) in filters.criteria() {
            let Some(&(_, column, kind)) = self.table.filters.iter().find(|(other, ..)| *other == key) else {
                return Err(Error::new(
                    ErrorKind::BadRequest,
                    format!("the records are not filtered by {key:?}"),
                ));
            };
            if !kind.takes(criterion) {
                return Err(Error::new(
                    ErrorKind::BadRequest,
                    format!("{key:?} is filtered as {kind:?}"),
                ));
            }
            let mut both = Vec::new();
            match criterion {
                Criterion::Contains(text) => {
                    values.add(pattern(text));
                    both.push(D::holds(column, "?"));
                }
                Criterion::Between(from, to) => {
                    for (bound, operator) in [(from, ">="), (to, "<=")] {
                        match bound {
                            Some(Number::Whole(n)) => values.add(*n),
                            Some(Number::Fraction(n)) => values.add(*n),
                            None => continue,
                        };
                        both.push(format!("{column} {operator} ?"));
                    }
                }
                Criterion::Dates(from, to) => {
                    if let Some(from) = from {
                        values.add(from.as_str().to_owned());
                        both.push(format!("{column} >= {}", D::day("?")));
                    }
                    if let Some(to) = to {
                        values.add(to.as_str().to_owned());
                        both.push(format!("{column} < {}", D::day_after("?")));
                    }
                }
                Criterion::AnyOf(any) if any.is_empty() => both.push("1 = 0".to_owned()),
                Criterion::AnyOf(any) => {
                    for value in any {
                        values.add(value.clone());
                    }
                    let parameters = vec!["?"; any.len()].join(", ");
                    both.push(format!("CAST({column} AS TEXT) IN ({parameters})"));
                }
                Criterion::Is(yes) => {
                    values.add(*yes);
                    both.push(format!("{column} = ?"));
                }
                Criterion::Refers(key) => {
                    values.add(key.clone());
                    both.push(format!("CAST({column} AS TEXT) = ?"));
                }
            }
            conditions.extend(both);
        }
        Ok(conditions)
    }

    /// Whether there is a record whose key is `key`, in the scope.
    async fn exists(&self, key: &R::Id, cx: &PageContext<'_>) -> Result<bool>
    where
        R::Id: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    {
        let mut values = Values::new();
        let conditions = self.conditions(Some(key), cx, &mut values)?;
        let sql = numbered::<D>(&format!(
            "SELECT COUNT(*) FROM {}{}",
            self.table.name,
            where_clause(&conditions)
        ));
        let row = D::Database::fetch_first(&self.pool, sql, values.into_arguments()?)
            .await
            .map_err(failed)?;
        Ok(match row {
            Some(row) => D::Database::first_number(&row).map_err(failed)? > 0,
            None => false,
        })
    }

    /// How the version of a record is kept.
    fn versioning(&self) -> Versioning {
        match (self.table.version, D::row_version()) {
            (Some(column), _) => Versioning::Column(column),
            (None, Some(expression)) => Versioning::Expression(expression),
            (None, None) => Versioning::Values,
        }
    }

    /// The columns the records write, as text, each named as its value is read back.
    fn texts(&self) -> Vec<String> {
        self.table
            .columns
            .iter()
            .enumerate()
            .map(|(n, column)| format!("CAST({column} AS TEXT) AS {VALUE}{n}"))
            .collect()
    }

    /// The values of the columns the records write, as text, of the record whose key is `key`, in the scope, if
    /// there is one.
    async fn values_of(&self, key: &R::Id, cx: &PageContext<'_>) -> Result<Option<Vec<Option<String>>>>
    where
        R::Id: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    {
        let mut values = Values::new();
        let conditions = self.conditions(Some(key), cx, &mut values)?;
        let mut selected = vec![self.table.key.to_owned()];
        selected.extend(self.texts());
        let sql = numbered::<D>(&format!(
            "SELECT {} FROM {}{}",
            selected.join(", "),
            self.table.name,
            where_clause(&conditions)
        ));
        let row = D::Database::fetch_first(&self.pool, sql, values.into_arguments()?)
            .await
            .map_err(failed)?;
        row.map(|row| self.read_values(&row)).transpose()
    }

    /// The values of the columns the records write, as text, that `row` holds.
    fn read_values(&self, row: &<D::Database as Database>::Row) -> Result<Vec<Option<String>>> {
        (0..self.table.columns.len())
            .map(|n| D::Database::text(row, &format!("{VALUE}{n}")).map_err(failed))
            .collect()
    }

    /// The conditions that the columns the records write still hold `read`, with their values bound into `values`.
    fn unchanged<'q>(&self, read: &'q [Option<String>], values: &mut Values<'q, D::Database>) -> Vec<String>
    where
        Option<String>: Encode<'q, D::Database> + Type<D::Database>,
    {
        self.table
            .columns
            .iter()
            .zip(read)
            .map(|(column, value)| {
                values.add(value.clone());
                D::same(&format!("CAST({column} AS TEXT)"), "?")
            })
            .collect()
    }

    /// What came of an update or a delete of the record whose key is `key` that changed `changed` rows.
    async fn written(&self, changed: u64, key: &R::Id, cx: &PageContext<'_>) -> Result<Written>
    where
        R::Id: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    {
        if changed > 0 {
            return Ok(Written::Done);
        }
        Ok(if self.exists(key, cx).await? {
            Written::Changed
        } else {
            Written::Gone
        })
    }
}

/// The prefix of the names under which the values of a record of a table without a version are read.
const VALUE: &str = "bails_value_";

/// The name under which the version of a record of a table whose database keeps one is read.
const VERSION: &str = "bails_version";

/// How [`SqlCrud`] keeps the version of a record.
enum Versioning {
    /// In a column of the table.
    Column(&'static str),
    /// In an expression the database gives for each row, as PostgreSQL's `xmin`.
    Expression(&'static str),
    /// As a hash of the values of the columns the records write.
    Values,
}

/// The version of a record whose columns hold `values`, as text: the same in every process, as the FNV-1a hash.
fn hash(values: &[Option<String>]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for value in values {
        match value {
            None => eat(&[0]),
            Some(text) => {
                eat(&[1]);
                eat(&(text.len() as u64).to_le_bytes());
                eat(text.as_bytes());
            }
        }
    }
    hash
}

/// The pattern of `LIKE` that holds `text`, its `%`, `_` and `\\` taken as they are.
fn pattern(text: &str) -> String {
    let mut pattern = String::with_capacity(text.len() + 2);
    pattern.push('%');
    for c in text.chars() {
        if matches!(c, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

fn failed(error: sqlx::Error) -> Error {
    Error::internal("the database refused a statement of the records", error)
}

/// `conditions` as a `WHERE` clause, or nothing.
fn where_clause(conditions: &[String]) -> String {
    if conditions.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conditions.join(" AND "))
    }
}

/// A count, a limit or an offset as a `BIGINT`.
fn bigint(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

impl<D, R> DataProvider for SqlCrud<D, R>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: TableRecord<D::Database> + 'static,
    R::Id: for<'q> Encode<'q, D::Database> + Type<D::Database> + for<'r> Decode<'r, D::Database>,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    Option<String>: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    f64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    bool: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    type Row = R;
    type Filter = Filters;

    async fn count(&self, filter: &Filters, cx: &PageContext<'_>) -> Result<u64> {
        let mut values = Values::new();
        let mut conditions = self.conditions(None, cx, &mut values)?;
        conditions.extend(self.filtered(filter, &mut values)?);
        let sql = numbered::<D>(&format!(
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
        let mut conditions = self.conditions(None, cx, &mut values)?;
        conditions.extend(self.filtered(query.filter, &mut values)?);
        let key = self.table.key;
        let order = match query
            .sort
            .and_then(|sort| Some((self.table.sorted_by(&sort.key)?, sort.order)))
        {
            Some((column, SortOrder::Ascending)) => format!("{column} ASC, {key} ASC"),
            Some((column, SortOrder::Descending)) => format!("{column} DESC, {key} ASC"),
            None => format!("{key} ASC"),
        };
        values.add(bigint(query.count)).add(bigint(query.first));
        let sql = numbered::<D>(&format!(
            "SELECT * FROM {}{} ORDER BY {order} LIMIT ? OFFSET ?",
            self.table.name,
            where_clause(&conditions)
        ));
        let rows = D::Database::fetch_all(&self.pool, sql, values.into_arguments()?)
            .await
            .map_err(failed)?;
        rows.iter().map(|row| R::from_row(row).map_err(failed)).collect()
    }

    async fn row(&self, key: &R::Id, cx: &PageContext<'_>) -> Result<Option<R>> {
        Ok(CrudProvider::find(self, key, cx)
            .await?
            .map(|versioned| versioned.record))
    }
}

impl<D, R> CrudProvider for SqlCrud<D, R>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: TableRecord<D::Database> + 'static,
    R::Id: for<'q> Encode<'q, D::Database> + Type<D::Database> + for<'r> Decode<'r, D::Database>,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    String: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    Option<String>: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    f64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    bool: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    async fn find(&self, key: &R::Id, cx: &PageContext<'_>) -> Result<Option<Versioned<R>>> {
        let mut values = Values::new();
        let conditions = self.conditions(Some(key), cx, &mut values)?;
        let versioning = self.versioning();
        let mut selected = vec!["*".to_owned()];
        match versioning {
            Versioning::Column(_) => {}
            Versioning::Expression(expression) => selected.push(format!("{expression} AS {VERSION}")),
            Versioning::Values => selected.extend(self.texts()),
        }
        let sql = numbered::<D>(&format!(
            "SELECT {} FROM {}{}",
            selected.join(", "),
            self.table.name,
            where_clause(&conditions)
        ));
        let row = D::Database::fetch_first(&self.pool, sql, values.into_arguments()?)
            .await
            .map_err(failed)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let version = match versioning {
            Versioning::Column(column) => D::Database::number(&row, column).map_err(failed)?,
            Versioning::Expression(_) => D::Database::number(&row, VERSION).map_err(failed)?,
            Versioning::Values => {
                return Ok(Some(Versioned {
                    record: R::from_row(&row).map_err(failed)?,
                    version: hash(&self.read_values(&row)?),
                }));
            }
        };
        Ok(Some(Versioned {
            record: R::from_row(&row).map_err(failed)?,
            version: u64::try_from(version)
                .map_err(|_| Error::new(ErrorKind::Internal, format!("a record's version is {version}")))?,
        }))
    }

    async fn save(&self, record: &R, version: Option<u64>, cx: &PageContext<'_>) -> Result<Saved<R::Id>> {
        match (record.id(), version) {
            (None, _) => self.insert(record, cx).await.map(Saved::Inserted),
            (Some(id), Some(version)) => self.update(&id, version, record, cx).await,
            (Some(_), None) => Ok(Saved::Stale),
        }
    }

    async fn delete(&self, key: &R::Id, version: u64, cx: &PageContext<'_>) -> Result<Written> {
        let versioning = self.versioning();
        let read = match versioning {
            Versioning::Values => match self.values_of(key, cx).await? {
                None => return Ok(Written::Gone),
                Some(read) if hash(&read) == version => read,
                Some(_) => return Ok(Written::Changed),
            },
            _ => Vec::new(),
        };
        let mut values = Values::new();
        let mut conditions = self.conditions(Some(key), cx, &mut values)?;
        match versioning {
            Versioning::Column(expression) | Versioning::Expression(expression) => {
                let Ok(at) = i64::try_from(version) else {
                    return self.written(0, key, cx).await;
                };
                conditions.push(format!("{expression} = ?"));
                values.add(at);
            }
            Versioning::Values => conditions.extend(self.unchanged(&read, &mut values)),
        }
        let sql = numbered::<D>(&format!("DELETE FROM {}{}", self.table.name, where_clause(&conditions)));
        let changed = D::Database::execute(&self.pool, sql, values.into_arguments()?)
            .await
            .map_err(failed)?;
        self.written(changed, key, cx).await
    }
}

impl<D, R> SqlCrud<D, R>
where
    D: RecordsDialect,
    D::Database: RecordsSql,
    R: TableRecord<D::Database> + 'static,
    R::Id: for<'q> Encode<'q, D::Database> + Type<D::Database> + for<'r> Decode<'r, D::Database>,
    i64: for<'q> Encode<'q, D::Database> + Type<D::Database>,
    Option<String>: for<'q> Encode<'q, D::Database> + Type<D::Database>,
{
    /// Inserts `record` at version 1, and gives the id the database chose.
    async fn insert(&self, record: &R, cx: &PageContext<'_>) -> Result<R::Id> {
        let table = &*self.table;
        let mut values = Values::new();
        record.bind(&mut values);
        let mut columns = table.columns.clone();
        let mut written: Vec<&str> = vec!["?"; columns.len()];
        if let Some(version) = table.version {
            columns.push(version);
            written.push("1");
        }
        if let Some(scope) = &self.scope {
            columns.push(scope.column);
            written.push("?");
            (scope.value)(cx, &mut values)?;
        }
        let sql = numbered::<D>(&format!(
            "INSERT INTO {} ({}) VALUES ({}) RETURNING {}",
            table.name,
            columns.join(", "),
            written.join(", "),
            table.key
        ));
        let row = D::Database::fetch_first(&self.pool, sql, values.into_arguments()?)
            .await
            .map_err(failed)?
            .ok_or_else(|| Error::new(ErrorKind::Internal, "an insert of the records gave no key"))?;
        D::Database::key(&row, table.key).map_err(failed)
    }

    /// Writes `record` over the record whose id is `key`, when it is at `version`.
    async fn update(&self, key: &R::Id, version: u64, record: &R, cx: &PageContext<'_>) -> Result<Saved<R::Id>> {
        let versioning = self.versioning();
        let read = match versioning {
            Versioning::Values => match self.values_of(key, cx).await? {
                Some(read) if hash(&read) == version => read,
                _ => return Ok(Saved::Stale),
            },
            _ => Vec::new(),
        };
        let table = &*self.table;
        let mut values = Values::new();
        record.bind(&mut values);
        let mut set: Vec<String> = table.columns.iter().map(|column| format!("{column} = ?")).collect();
        let mut conditions = self.conditions(Some(key), cx, &mut values)?;
        match versioning {
            Versioning::Column(column) => {
                let Ok(at) = i64::try_from(version) else {
                    return Ok(Saved::Stale);
                };
                set.push(format!("{column} = {column} + 1"));
                conditions.push(format!("{column} = ?"));
                values.add(at);
            }
            Versioning::Expression(expression) => {
                let Ok(at) = i64::try_from(version) else {
                    return Ok(Saved::Stale);
                };
                conditions.push(format!("{expression} = ?"));
                values.add(at);
            }
            Versioning::Values => conditions.extend(self.unchanged(&read, &mut values)),
        }
        let sql = numbered::<D>(&format!(
            "UPDATE {} SET {}{}",
            table.name,
            set.join(", "),
            where_clause(&conditions)
        ));
        let changed = D::Database::execute(&self.pool, sql, values.into_arguments()?)
            .await
            .map_err(failed)?;
        Ok(if changed > 0 { Saved::Updated } else { Saved::Stale })
    }
}
