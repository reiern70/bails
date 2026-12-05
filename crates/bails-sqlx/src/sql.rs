//! What the store asks of a database's driver: run a statement with its values, and read the kinds of rows it
//! reads. Written once, for every `sqlx` database that handles the types the store uses.

use bails::BoxFuture;
use sqlx::database::HasStatementCache;
use sqlx::query::Query;
use sqlx::{ColumnIndex, Database, Decode, Encode, Executor, IntoArguments, Pool, Row, Type};

/// A value bound to a statement's parameter.
#[derive(Clone, Debug)]
pub enum Value {
    /// A `BIGINT`.
    Int(i64),
    /// A string.
    Text(String),
    /// A `BLOB` or `BYTEA`.
    Bytes(Vec<u8>),
}

/// The number of rows a statement changed, which `sqlx` gives through each driver's own type.
pub trait RowsAffected {
    /// The number of rows the statement changed.
    fn rows_affected(&self) -> u64;
}

#[cfg(feature = "postgres")]
impl RowsAffected for sqlx::postgres::PgQueryResult {
    fn rows_affected(&self) -> u64 {
        sqlx::postgres::PgQueryResult::rows_affected(self)
    }
}

#[cfg(feature = "mysql")]
impl RowsAffected for sqlx::mysql::MySqlQueryResult {
    fn rows_affected(&self) -> u64 {
        sqlx::mysql::MySqlQueryResult::rows_affected(self)
    }
}

#[cfg(feature = "sqlite")]
impl RowsAffected for sqlx::sqlite::SqliteQueryResult {
    fn rows_affected(&self) -> u64 {
        sqlx::sqlite::SqliteQueryResult::rows_affected(self)
    }
}

/// A `sqlx` database the [`DatabaseStore`](crate::DatabaseStore) can use: one that binds and reads `BIGINT`s, strings
/// and bytes. Every such database is one, PostgreSQL, SQLite and MySQL among them.
pub trait Sql: Database {
    #[doc(hidden)]
    fn execute<'a>(pool: &'a Pool<Self>, sql: &'a str, values: Vec<Value>) -> BoxFuture<'a, Result<u64, sqlx::Error>>;

    #[doc(hidden)]
    fn fetch_bytes<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Option<Vec<u8>>, sqlx::Error>>;

    #[doc(hidden)]
    fn fetch_pairs<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Vec<(i64, i64)>, sqlx::Error>>;

    #[doc(hidden)]
    fn fetch_int<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Option<i64>, sqlx::Error>>;

    /// The two integer columns, either `NULL`, of the first row a query gives, if it gives one.
    #[allow(clippy::type_complexity)]
    fn fetch_int_pair<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Option<(Option<i64>, Option<i64>)>, sqlx::Error>>;

    /// The string of the first column of every row a query gives.
    #[doc(hidden)]
    fn fetch_texts<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Vec<String>, sqlx::Error>>;
}

impl<DB> Sql for DB
where
    DB: Database + HasStatementCache,
    DB::QueryResult: RowsAffected,
    for<'c> &'c mut DB::Connection: Executor<'c, Database = DB>,
    for<'q> DB::Arguments<'q>: IntoArguments<'q, DB>,
    i64: Type<DB> + for<'q> Encode<'q, DB> + for<'r> Decode<'r, DB>,
    String: Type<DB> + for<'q> Encode<'q, DB> + for<'r> Decode<'r, DB>,
    Vec<u8>: Type<DB> + for<'q> Encode<'q, DB> + for<'r> Decode<'r, DB>,
    usize: ColumnIndex<DB::Row>,
{
    fn execute<'a>(pool: &'a Pool<Self>, sql: &'a str, values: Vec<Value>) -> BoxFuture<'a, Result<u64, sqlx::Error>> {
        Box::pin(async move {
            let done = bind(sqlx::query(sql), values).execute(pool).await?;
            Ok(done.rows_affected())
        })
    }

    fn fetch_bytes<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Option<Vec<u8>>, sqlx::Error>> {
        Box::pin(async move {
            let row = bind(sqlx::query(sql), values).fetch_optional(pool).await?;
            row.map(|row| row.try_get(0)).transpose()
        })
    }

    fn fetch_pairs<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Vec<(i64, i64)>, sqlx::Error>> {
        Box::pin(async move {
            let rows = bind(sqlx::query(sql), values).fetch_all(pool).await?;
            rows.iter().map(|row| Ok((row.try_get(0)?, row.try_get(1)?))).collect()
        })
    }

    fn fetch_int<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Option<i64>, sqlx::Error>> {
        Box::pin(async move {
            let row = bind(sqlx::query(sql), values).fetch_optional(pool).await?;
            row.map(|row| row.try_get(0)).transpose()
        })
    }

    fn fetch_int_pair<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Option<(Option<i64>, Option<i64>)>, sqlx::Error>> {
        Box::pin(async move {
            let row = bind(sqlx::query(sql), values).fetch_optional(pool).await?;
            row.map(|row| Ok((row.try_get(0)?, row.try_get(1)?))).transpose()
        })
    }

    fn fetch_texts<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Vec<String>, sqlx::Error>> {
        Box::pin(async move {
            let rows = bind(sqlx::query(sql), values).fetch_all(pool).await?;
            rows.iter().map(|row| row.try_get(0)).collect()
        })
    }
}

fn bind<'q, DB>(mut query: Query<'q, DB, DB::Arguments<'q>>, values: Vec<Value>) -> Query<'q, DB, DB::Arguments<'q>>
where
    DB: Database,
    i64: Type<DB> + Encode<'q, DB>,
    String: Type<DB> + Encode<'q, DB>,
    Vec<u8>: Type<DB> + Encode<'q, DB>,
{
    for value in values {
        query = match value {
            Value::Int(value) => query.bind(value),
            Value::Text(value) => query.bind(value),
            Value::Bytes(value) => query.bind(value),
        };
    }
    query
}
