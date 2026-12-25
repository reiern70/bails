//! How the MCP server reads and writes the tables: the SQL of SQLite.

use std::time::{Duration, Instant};

use bails_sqlx::{Counted, Dated, Held};
use serde_json::{Map, Value, json};
use sqlx::error::DatabaseError;
use sqlx::sqlite::{Sqlite, SqliteConnection, SqlitePool, SqlitePoolOptions, SqliteRow};
use sqlx::types::chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use sqlx::{QueryBuilder, Row, Transaction, TypeInfo, ValueRef};

use super::{Change, Column, Kind, Listed, MAX_LISTED, MAX_READ, Record, Table, Values};

/// How long a tool may take.
const LIMIT: Duration = Duration::from_secs(10);

/// The pool the server takes its connections from: of the database of the application's `pool`, and apart from it, for
/// these end what takes too long.
pub(super) fn pool(pool: &SqlitePool) -> SqlitePool {
    SqlitePoolOptions::new()
        .max_connections(5)
        .connect_lazy_with((*pool.connect_options()).clone())
}

/// Begins a transaction of a tool, which only `reads` or writes too: then no one else writes until it ends.
pub(super) async fn begin(pool: &SqlitePool, reads: bool) -> Result<Transaction<'static, Sqlite>, sqlx::Error> {
    let mut transaction = pool.begin_with(if reads { "begin" } else { "begin immediate" }).await?;
    let start = Instant::now();
    transaction
        .lock_handle()
        .await?
        .set_progress_handler(10_000, move || start.elapsed() < LIMIT);
    Ok(transaction)
}

/// The record of `table` with `key`; the transaction keeps it from changes.
pub(super) async fn find(
    connection: &mut SqliteConnection,
    table: &Table,
    key: &Values,
    _kept: bool,
) -> Result<Option<Record>, sqlx::Error> {
    let mut sql = QueryBuilder::new(format!("select {} from {} t", selected(table, None), table.sql));
    of_key(&mut sql, table, key)?;
    let row = sql.build().fetch_optional(connection).await?;
    row.map(|row| record(table, &row, MAX_READ)).transpose()
}

/// Creates the record of `table` with `values`, and gives it.
pub(super) async fn insert(
    connection: &mut SqliteConnection,
    table: &Table,
    values: &Values,
) -> Result<Record, sqlx::Error> {
    let mut sql = QueryBuilder::new(format!("insert into {}", table.sql));
    if values.is_empty() {
        sql.push(" default values");
    } else {
        let names: Vec<&str> = values.iter().map(|(column, _)| column.sql).collect();
        sql.push(format!(" ({}) values (", names.join(", ")));
        for (n, (column, text)) in values.iter().enumerate() {
            if n > 0 {
                sql.push(", ");
            }
            bind(&mut sql, column, text)?;
        }
        sql.push(")");
    }
    let keys: Vec<&str> = table.keys().map(|column| column.sql).collect();
    sql.push(format!(" returning {}", keys.join(", ")));
    // All its rows, for the statement ends after them.
    let rows = sql.build().fetch_all(&mut *connection).await?;
    let row = rows.first().ok_or(sqlx::Error::RowNotFound)?;
    let mut key = Vec::new();
    for (n, column) in table.keys().enumerate() {
        key.push((column, held(row, n)?));
    }
    let record = find(connection, table, &key, false).await?;
    record.ok_or(sqlx::Error::RowNotFound)
}

/// Gives `values` to the record of `table` with `key`, and gives it.
pub(super) async fn update(
    connection: &mut SqliteConnection,
    table: &Table,
    key: &Values,
    values: &Values,
) -> Result<Option<Record>, sqlx::Error> {
    let mut sql = QueryBuilder::new(format!("update {} as t set ", table.sql));
    for (n, (column, text)) in values.iter().enumerate() {
        sql.push(if n > 0 { ", " } else { "" });
        sql.push(format!("{} = ", column.sql));
        bind(&mut sql, column, text)?;
    }
    of_key(&mut sql, table, key)?;
    sql.build().execute(&mut *connection).await?;
    find(connection, table, key, false).await
}

/// Deletes the record of `table` with `key`; whether there was one.
pub(super) async fn delete(
    connection: &mut SqliteConnection,
    table: &Table,
    key: &Values,
) -> Result<bool, sqlx::Error> {
    let mut sql = QueryBuilder::new(format!("delete from {} as t", table.sql));
    of_key(&mut sql, table, key)?;
    Ok(sql.build().execute(connection).await?.rows_affected() == 1)
}

/// The records of `table` that `listed` asks for.
pub(super) async fn list(
    connection: &mut SqliteConnection,
    table: &Table,
    listed: Listed,
) -> Result<Vec<Record>, sqlx::Error> {
    let selected = selected(table, Some(MAX_LISTED));
    let mut sql = QueryBuilder::new(format!("select {selected} from {} t where true", table.sql));
    if let Some(pattern) = &listed.search {
        sql.push(" and (false");
        for column in table.columns.iter().filter(|column| matches!(column.kind, Kind::Text)) {
            sql.push(format!(" or cast(t.{} as text) like ", column.sql));
            sql.push_bind(pattern.clone());
            sql.push(" escape '\\'");
        }
        sql.push(")");
    }
    for (column, text) in &listed.values {
        sql.push(format!(" and t.{}", column.sql));
        if text.is_none() {
            sql.push(" is null");
        } else {
            sql.push(" = ");
            bind(&mut sql, column, text)?;
        }
    }
    let order: Vec<String> = table.ordered().map(|column| format!("t.{}", column.sql)).collect();
    if !order.is_empty() {
        sql.push(format!(" order by {}", order.join(", ")));
    }
    sql.push(format!(" limit {} offset {}", listed.limit, listed.offset));
    let rows = sql.build().fetch_all(connection).await?;
    rows.iter().map(|row| record(table, row, MAX_LISTED)).collect()
}

/// Writes `change` of a record of `table` by an agent of `role` into the audit log.
pub(super) async fn log(
    connection: &mut SqliteConnection,
    role: &str,
    table: &Table,
    change: Change<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "insert into {} (changed_at, changed_by, changed_table, changed_key, action, \"before\", \"after\") \
         values (strftime('%Y-%m-%d %H:%M:%f', 'now') || '+00', ?, ?, ?, ?, ?, ?)",
        crate::audit::LOG
    )))
    .bind(format!("mcp:{role}"))
    .bind(table.sql)
    .bind(change.key)
    .bind(change.action)
    .bind(change.before)
    .bind(change.after)
    .execute(connection)
    .await?;
    Ok(())
}

/// What an agent is told of `error`, when it is of its values.
pub(super) fn told(error: &dyn DatabaseError) -> Option<String> {
    let code: i32 = error.code()?.parse().ok()?;
    match code & 0xFF {
        // `SQLITE_BUSY`, `SQLITE_LOCKED` and `SQLITE_INTERRUPT`.
        5 | 6 | 9 => Some("the database took too long".to_owned()),
        // `SQLITE_TOOBIG`, `SQLITE_CONSTRAINT`, also of what a trigger raises, and `SQLITE_MISMATCH`.
        18..=20 => Some(error.message().to_owned()),
        _ => None,
    }
}

/// The columns of a select of the records `t`: those that may be long cut after one character more than `most`, which
/// tells they were.
fn selected(table: &Table, most: Option<usize>) -> String {
    let columns = table.columns.iter().map(|column| {
        let sql = column.sql;
        match (&column.kind, most) {
            (Kind::Text | Kind::Json, Some(most)) => format!("substr(t.{sql}, 1, {})", most + 1),
            _ => format!("t.{sql}"),
        }
    });
    columns.collect::<Vec<_>>().join(", ")
}

/// Adds to `sql` the condition that keeps the record of `table` with `key`: a date or a time is the one the column holds
/// as the text given, whatever its form, else the one written as the pages write it.
fn of_key(sql: &mut QueryBuilder<'static, Sqlite>, table: &Table, key: &Values) -> Result<(), sqlx::Error> {
    for (n, (column, text)) in key.iter().enumerate() {
        sql.push(if n == 0 { " where " } else { " and " });
        sql.push(format!("t.{} = ", column.sql));
        if matches!(column.kind, Kind::Date | Kind::Time | Kind::Timestamp | Kind::Moment) {
            sql.push(format!("coalesce((select k.{0} from {1} k where k.{0} = ", column.sql, table.sql));
            sql.push_bind(text.clone());
            sql.push(" limit 1), ");
            // What is no date may still be what the column holds.
            if bind(sql, column, text).is_err() {
                sql.push("null");
            }
            sql.push(")");
        } else {
            bind(sql, column, text)?;
        }
    }
    Ok(())
}

/// Adds to `sql` the value `text` of `column`, written as the pages write it; SQLite would take any, so one that is
/// not of the column's kind is refused here.
fn bind(
    sql: &mut QueryBuilder<'static, Sqlite>,
    column: &Column,
    text: &Option<String>,
) -> Result<(), sqlx::Error> {
    let Some(text) = text else {
        sql.push("null");
        return Ok(());
    };
    let wrong = |what: &str| sqlx::Error::Encode(format!("{} is not {what}", column.name).into());
    match column.kind {
        Kind::Bool => sql.push_bind(text == "true" || text == "1"),
        Kind::Integer => sql.push_bind(text.parse::<i64>().map_err(|_| wrong("a whole number of 64 bits"))?),
        Kind::Float => sql.push_bind(text.parse::<f64>().map_err(|_| wrong("a number"))?),
        Kind::Date => {
            let date = NaiveDate::parse_from_str(text, "%Y-%m-%d").map_err(|_| wrong("a date"))?;
            dated(sql, column, date)
        }
        Kind::Time => {
            let time = NaiveTime::parse_from_str(text, "%H:%M:%S%.f");
            let time = time.or_else(|_| NaiveTime::parse_from_str(text, "%H:%M"));
            sql.push_bind(time.map_err(|_| wrong("a time"))?)
        }
        Kind::Timestamp => {
            let moment = NaiveDateTime::parse_from_str(&text.replacen(' ', "T", 1), "%Y-%m-%dT%H:%M:%S%.f");
            dated(sql, column, moment.map_err(|_| wrong("a date and a time"))?)
        }
        Kind::Moment => {
            let moment = DateTime::parse_from_rfc3339(text).map_err(|_| wrong("a moment"))?;
            dated(sql, column, moment.with_timezone(&Utc))
        }
        _ => sql.push_bind(text.clone()),
    };
    Ok(())
}

/// What the numbers of `column` count, if it holds dates or moments as numbers.
fn counted(column: &Column) -> Option<Counted> {
    column.cast.parse().ok()
}

/// Adds `value` of `column` to `sql`, as the number that counts it if the column holds such.
fn dated<'s, T>(
    sql: &'s mut QueryBuilder<'static, Sqlite>,
    column: &Column,
    value: T,
) -> &'s mut QueryBuilder<'static, Sqlite>
where
    T: Dated + sqlx::Encode<'static, Sqlite> + sqlx::Type<Sqlite> + 'static,
{
    match counted(column) {
        Some(counted) => sql.push_bind(counted.count(&value)),
        None => sql.push_bind(value),
    }
}

/// The date or the moment the number `text` of `column` counts, as `form` writes it; none for the key of a record it is
/// not found by.
fn read<T: Dated>(column: &Column, text: &str, form: impl Fn(&T) -> String) -> Option<Value> {
    let counted = counted(column)?;
    let held = match text.parse() {
        Ok(number) => Held::Whole(number),
        Err(_) => Held::Fraction(text.parse().ok()?),
    };
    let value: T = counted.read(&held)?;
    (!column.key || counted.count(&value).to_string() == text).then(|| json!(form(&value)))
}

/// Whether `text` is a date and a time as the pages write them.
fn written(text: &str) -> bool {
    let moment = NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f");
    moment.is_ok_and(|moment| moment.format("%F %T%.f").to_string() == text)
}

/// The value of the column `n` of `row` as text; none for a null, and for bytes.
fn held(row: &SqliteRow, n: usize) -> Result<Option<String>, sqlx::Error> {
    let kind = row.try_get_raw(n)?.type_info().name().to_owned();
    Ok(match kind.as_str() {
        "INTEGER" => row.try_get::<Option<i64>, _>(n)?.map(|number| number.to_string()),
        "REAL" => row.try_get::<Option<f64>, _>(n)?.map(|number| number.to_string()),
        "TEXT" => row.try_get::<Option<String>, _>(n)?,
        _ => None,
    })
}

/// The record of `row`, of the columns [`selected`] of `table`, given with at most `most` characters of a value.
fn record(table: &Table, row: &SqliteRow, most: usize) -> Result<Record, sqlx::Error> {
    let (mut shown, mut logged, mut key) = (Map::new(), Map::new(), Vec::new());
    for (n, column) in table.columns.iter().enumerate() {
        let text = held(row, n)?;
        if column.key {
            key.push(text.clone().unwrap_or_default());
        }
        let value = text.as_ref().map_or(Value::Null, |text| value(column, text, most));
        shown.insert(column.name.to_owned(), value);
        logged.insert(column.name.to_owned(), json!(text));
    }
    if key.len() > 1 {
        for part in &mut key {
            *part = part.replace('\\', r"\\").replace(',', r"\,");
        }
    }
    Ok(Record {
        shown: Value::Object(shown),
        logged: Value::Object(logged).to_string(),
        key: key.join(","),
    })
}

/// The value of `column` the database holds as `text`, as it is when it is of another kind.
fn value(column: &Column, text: &str, most: usize) -> Value {
    match (&column.kind, text) {
        (Kind::Bool, "0" | "1") => json!(text == "1"),
        (Kind::Integer | Kind::Float, _) => serde_json::from_str(text).unwrap_or_else(|_| json!(text)),
        (Kind::Json, _) if text.chars().nth(most).is_none() => {
            serde_json::from_str(text).unwrap_or_else(|_| json!(text))
        }
        (Kind::Timestamp, _) if written(text) => json!(text.replacen(' ', "T", 1)),
        (Kind::Date, _) => read(column, text, NaiveDate::to_string).unwrap_or_else(|| json!(text)),
        (Kind::Timestamp, _) => {
            let form = |moment: &NaiveDateTime| moment.format("%FT%T").to_string();
            read(column, text, form).unwrap_or_else(|| json!(text))
        }
        (Kind::Moment, _) => read(column, text, DateTime::<Utc>::to_rfc3339).unwrap_or_else(|| json!(text)),
        _ => json!(text),
    }
}
