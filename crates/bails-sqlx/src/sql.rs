//! What the store asks of a database's driver: run a statement with its values, and read the kinds of rows it
//! reads. Written once, for every `sqlx` database that handles the types the store uses.
//!
//! Every statement runs to its end, even one whose first row is all the store reads (#362): a database ends a
//! statement outside a transaction by committing it, and `sqlx`'s `fetch_optional` stops after the first row and
//! drops what the end brings, an error included. An `INSERT … RETURNING` whose commit failed, which SQLite then rolled
//! back, would have answered with its row all the same, as if it had gone in: a render spent first with no row, then
//! spent first again. Read to the end with `fetch_all`, such a statement fails.
//!
//! A statement SQLite refuses as busy, after the pool's busy timeout, runs again, a few times (#254): see
//! [`busy`] for why it changed nothing, so running it again is running it for the first time.

use std::future::Future;
use std::time::Duration;

use bails::BoxFuture;
use sqlx::database::HasStatementCache;
use sqlx::query::Query;
use sqlx::{AssertSqlSafe, ColumnIndex, Database, Decode, Encode, Executor, IntoArguments, Pool, Row, Type};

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

    /// The two integers and the bytes of the first three columns of every row a query gives.
    #[doc(hidden)]
    #[allow(clippy::type_complexity)]
    fn fetch_int_int_bytes<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Vec<(i64, i64, Vec<u8>)>, sqlx::Error>>;

    /// The four integers and the bytes of the first five columns of every row a query gives.
    #[doc(hidden)]
    #[allow(clippy::type_complexity)]
    fn fetch_ints_bytes<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Vec<([i64; 4], Vec<u8>)>, sqlx::Error>>;
}

impl<DB> Sql for DB
where
    DB: Database + HasStatementCache,
    DB::QueryResult: RowsAffected,
    for<'c> &'c mut DB::Connection: Executor<'c, Database = DB>,
    DB::Arguments: IntoArguments<DB>,
    i64: Type<DB> + for<'q> Encode<'q, DB> + for<'r> Decode<'r, DB>,
    String: Type<DB> + for<'r> Decode<'r, DB>,
    Vec<u8>: Type<DB> + for<'r> Decode<'r, DB>,
    for<'q> &'q str: Type<DB> + Encode<'q, DB>,
    for<'q> &'q [u8]: Type<DB> + Encode<'q, DB>,
    usize: ColumnIndex<DB::Row>,
{
    fn execute<'a>(pool: &'a Pool<Self>, sql: &'a str, values: Vec<Value>) -> BoxFuture<'a, Result<u64, sqlx::Error>> {
        Box::pin(async move {
            let done = busy_retried(|| bind(query(sql), &values).execute(pool)).await?;
            Ok(done.rows_affected())
        })
    }

    fn fetch_bytes<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Option<Vec<u8>>, sqlx::Error>> {
        Box::pin(async move {
            let rows = busy_retried(|| bind(query(sql), &values).fetch_all(pool)).await?;
            rows.first().map(|row| row.try_get(0)).transpose()
        })
    }

    fn fetch_pairs<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Vec<(i64, i64)>, sqlx::Error>> {
        Box::pin(async move {
            let rows = busy_retried(|| bind(query(sql), &values).fetch_all(pool)).await?;
            rows.iter().map(|row| Ok((row.try_get(0)?, row.try_get(1)?))).collect()
        })
    }

    fn fetch_int<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Option<i64>, sqlx::Error>> {
        Box::pin(async move {
            let rows = busy_retried(|| bind(query(sql), &values).fetch_all(pool)).await?;
            rows.first().map(|row| row.try_get(0)).transpose()
        })
    }

    fn fetch_int_pair<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Option<(Option<i64>, Option<i64>)>, sqlx::Error>> {
        Box::pin(async move {
            let rows = busy_retried(|| bind(query(sql), &values).fetch_all(pool)).await?;
            rows.first()
                .map(|row| Ok((row.try_get(0)?, row.try_get(1)?)))
                .transpose()
        })
    }

    fn fetch_texts<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Vec<String>, sqlx::Error>> {
        Box::pin(async move {
            let rows = busy_retried(|| bind(query(sql), &values).fetch_all(pool)).await?;
            rows.iter().map(|row| row.try_get(0)).collect()
        })
    }

    fn fetch_int_int_bytes<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Vec<(i64, i64, Vec<u8>)>, sqlx::Error>> {
        Box::pin(async move {
            let rows = busy_retried(|| bind(query(sql), &values).fetch_all(pool)).await?;
            rows.iter()
                .map(|row| Ok((row.try_get(0)?, row.try_get(1)?, row.try_get(2)?)))
                .collect()
        })
    }

    fn fetch_ints_bytes<'a>(
        pool: &'a Pool<Self>,
        sql: &'a str,
        values: Vec<Value>,
    ) -> BoxFuture<'a, Result<Vec<([i64; 4], Vec<u8>)>, sqlx::Error>> {
        Box::pin(async move {
            let rows = busy_retried(|| bind(query(sql), &values).fetch_all(pool)).await?;
            rows.iter()
                .map(|row| {
                    Ok((
                        [row.try_get(0)?, row.try_get(1)?, row.try_get(2)?, row.try_get(3)?],
                        row.try_get(4)?,
                    ))
                })
                .collect()
        })
    }
}

/// How many times a statement runs, at most, while SQLite refuses it as busy (#254).
const BUSY_TRIES: u32 = 4;

/// Runs `statement`, and runs it again while SQLite refuses it as [busy](busy), [`BUSY_TRIES`] times in all, after a
/// pause a little longer each time, with a random part. Each try waits the pool's busy timeout within SQLite first.
/// Any other error, and the last try's, is the statement's.
async fn busy_retried<T, F>(mut statement: impl FnMut() -> F) -> Result<T, sqlx::Error>
where
    F: Future<Output = Result<T, sqlx::Error>>,
{
    let mut tried = 1;
    loop {
        match statement().await {
            Err(error) if tried < BUSY_TRIES && busy(&error) => {
                tracing::debug!(tried, %error, "SQLite was busy past the busy timeout; the statement runs again");
                tokio::time::sleep(busy_pause(tried)).await;
                tried += 1;
            }
            done => return done,
        }
    }
}

/// How long a statement SQLite refused as busy waits before it runs again: 10 to 50 ms times the tries so far, so
/// the statements that met do not meet again.
fn busy_pause(tried: u32) -> Duration {
    let tried = u64::from(tried);
    Duration::from_millis(tried * 10 + crate::random() % (tried * 40 + 1))
}

/// Whether SQLite refused a statement as busy: its result code is `SQLITE_BUSY` (5), or one of its extended codes,
/// `SQLITE_BUSY_RECOVERY`, `SQLITE_BUSY_SNAPSHOT` and `SQLITE_BUSY_TIMEOUT`, which keep 5 in their low byte. Never
/// another error, and never another database's, whose codes are not SQLite's.
///
/// Such a statement changed nothing, which is why the store runs it again (#254). The store runs each statement on
/// its own, outside a transaction, so SQLite opens one for it and commits it when it ends: a write that cannot take
/// the database's lock, within the busy timeout, is refused before it writes anything, and one whose commit cannot
/// take it, as in the rollback journal's mode, where the commit waits for the readers, is rolled back as a whole
/// (`sqlite3VdbeHalt` → `sqlite3RollbackAll`). As every statement runs to its end, the store sees that error, and
/// never takes the rows of a statement rolled back. A spend refused as busy spent nothing, then, and its next try
/// is its first: a render is never spent twice.
fn busy(error: &sqlx::Error) -> bool {
    #[cfg(feature = "sqlite")]
    {
        use sqlx::error::DatabaseError;

        const SQLITE_BUSY: i32 = 5;
        error
            .as_database_error()
            .and_then(|error| error.try_downcast_ref::<sqlx::sqlite::SqliteError>())
            .and_then(|error| error.code())
            .and_then(|code| code.parse::<i32>().ok())
            .is_some_and(|code| code & 0xFF == SQLITE_BUSY)
    }
    #[cfg(not(feature = "sqlite"))]
    {
        let _ = error;
        false
    }
}

/// The query of a statement of the store, which holds no value of a request: only the names of the store's tables, which
/// `checked` keeps to letters, digits and `_`, are written into it, and the values are bound.
fn query<DB: Database>(sql: &str) -> Query<'_, DB, DB::Arguments> {
    sqlx::query(AssertSqlSafe(sql))
}

/// `query` with `values` bound, borrowed, so a statement run again binds them without a copy.
fn bind<'q, DB>(mut query: Query<'q, DB, DB::Arguments>, values: &'q [Value]) -> Query<'q, DB, DB::Arguments>
where
    DB: Database,
    i64: Type<DB> + Encode<'q, DB>,
    &'q str: Type<DB> + Encode<'q, DB>,
    &'q [u8]: Type<DB> + Encode<'q, DB>,
{
    for value in values {
        query = match value {
            Value::Int(value) => query.bind(*value),
            Value::Text(value) => query.bind(value.as_str()),
            Value::Bytes(value) => query.bind(value.as_slice()),
        };
    }
    query
}
