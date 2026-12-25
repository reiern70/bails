//! How the MCP server reads and writes the tables: the SQL of MySQL and MariaDB.

use serde_json::{Map, Value, json};
use sqlx::error::DatabaseError;
use sqlx::mysql::{MySql, MySqlConnection, MySqlDatabaseError, MySqlPool, MySqlPoolOptions, MySqlRow};
use sqlx::types::chrono::{DateTime, Utc};
use sqlx::{Executor, QueryBuilder, Row, Transaction};

use super::{Change, Column, Kind, Listed, MAX_LISTED, MAX_READ, Record, Table, Values};

/// The pool the server takes its connections from: of the database of the application's `pool`, and apart from it, for
/// the sessions of these end what takes too long.
pub(super) fn pool(pool: &MySqlPool) -> MySqlPool {
    MySqlPoolOptions::new()
        .max_connections(5)
        .after_connect(|connection, _| {
            Box::pin(async move {
                let version: String = sqlx::query_scalar("select cast(version() as char)")
                    .fetch_one(&mut *connection)
                    .await?;
                let limit = if version.to_ascii_lowercase().contains("mariadb") {
                    "set session max_statement_time = 10"
                } else {
                    "set session max_execution_time = 10000"
                };
                connection.execute(limit).await?;
                connection.execute("set session innodb_lock_wait_timeout = 10").await?;
                Ok(())
            })
        })
        .connect_lazy_with((*pool.connect_options()).clone())
}

/// Begins a transaction of a tool, which only `reads` or writes too.
pub(super) async fn begin(pool: &MySqlPool, reads: bool) -> Result<Transaction<'static, MySql>, sqlx::Error> {
    if reads {
        pool.begin_with("start transaction read only").await
    } else {
        pool.begin().await
    }
}

/// The record of `table` with `key`; if it is to be `kept`, no one else changes it until the transaction ends.
pub(super) async fn find(
    connection: &mut MySqlConnection,
    table: &Table,
    key: &Values,
    kept: bool,
) -> Result<Option<Record>, sqlx::Error> {
    let mut sql = QueryBuilder::new(format!("select {} from {} t", selected(table, None), table.sql));
    of_key(&mut sql, key);
    if kept {
        sql.push(" for update");
    }
    let row = sql.build().fetch_optional(connection).await?;
    row.map(|row| record(table, &row, MAX_READ)).transpose()
}

/// Creates the record of `table` with `values`, and gives it.
pub(super) async fn insert(
    connection: &mut MySqlConnection,
    table: &Table,
    values: &Values,
) -> Result<Record, sqlx::Error> {
    let names: Vec<&str> = values.iter().map(|(column, _)| column.sql).collect();
    let mut sql = QueryBuilder::new(format!("insert into {} ({}) values (", table.sql, names.join(", ")));
    for (n, (column, text)) in values.iter().enumerate() {
        if n > 0 {
            sql.push(", ");
        }
        bind(&mut sql, column, text);
    }
    sql.push(")");
    let number = sql.build().execute(&mut *connection).await?.last_insert_id();
    let mut key = Vec::new();
    for column in table.keys() {
        let given = values.iter().find(|(given, _)| given.name == column.name);
        // A key that is not given is the one the database numbered.
        key.push((column, given.map_or_else(|| Some(number.to_string()), |(_, text)| text.clone())));
    }
    let record = find(connection, table, &key, false).await?;
    record.ok_or(sqlx::Error::RowNotFound)
}

/// Gives `values` to the record of `table` with `key`, and gives it.
pub(super) async fn update(
    connection: &mut MySqlConnection,
    table: &Table,
    key: &Values,
    values: &Values,
) -> Result<Option<Record>, sqlx::Error> {
    let mut sql = QueryBuilder::new(format!("update {} as t set ", table.sql));
    for (n, (column, text)) in values.iter().enumerate() {
        sql.push(if n > 0 { ", " } else { "" });
        sql.push(format!("t.{} = ", column.sql));
        bind(&mut sql, column, text);
    }
    of_key(&mut sql, key);
    sql.build().execute(&mut *connection).await?;
    find(connection, table, key, false).await
}

/// Deletes the record of `table` with `key`; whether there was one.
pub(super) async fn delete(connection: &mut MySqlConnection, table: &Table, key: &Values) -> Result<bool, sqlx::Error> {
    let mut sql = QueryBuilder::new(format!("delete t from {} as t", table.sql));
    of_key(&mut sql, key);
    Ok(sql.build().execute(connection).await?.rows_affected() == 1)
}

/// The records of `table` that `listed` asks for.
pub(super) async fn list(
    connection: &mut MySqlConnection,
    table: &Table,
    listed: Listed,
) -> Result<Vec<Record>, sqlx::Error> {
    let selected = selected(table, Some(MAX_LISTED));
    let mut sql = QueryBuilder::new(format!("select {selected} from {} t where true", table.sql));
    if let Some(pattern) = &listed.search {
        sql.push(" and (false");
        for column in table.columns.iter().filter(|column| matches!(column.kind, Kind::Text)) {
            sql.push(format!(" or cast(t.{} as char) like ", column.sql));
            sql.push_bind(pattern.clone());
        }
        sql.push(")");
    }
    for (column, text) in &listed.values {
        sql.push(format!(" and t.{}", column.sql));
        if text.is_none() {
            sql.push(" is null");
        } else {
            sql.push(" = ");
            compared(&mut sql, column, text);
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
    connection: &mut MySqlConnection,
    role: &str,
    table: &Table,
    change: Change<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "insert into {} (changed_at, changed_by, changed_table, changed_key, action, `before`, `after`) \
         values (concat(cast(utc_timestamp(6) as char), '+00'), ?, ?, ?, ?, ?, ?)",
        crate::audit::LOG
    )))
    .bind(format!("mcp:{role}"))
    // Quoted as the pages log it.
    .bind(table.sql.replace('`', "\""))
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
    let number = error.try_downcast_ref::<MySqlDatabaseError>().map(MySqlDatabaseError::number);
    // A query or the wait for a record that took too long.
    if matches!(number, Some(3024 | 1969 | 1205)) {
        return Some("the database took too long".to_owned());
    }
    // Wrong values, broken constraints, and what a trigger raises; some have only the number.
    let code = error.code();
    let code = code.as_deref().unwrap_or_default();
    let told = code.starts_with("22")
        || code.starts_with("23")
        || code == "45000"
        || matches!(number, Some(1265 | 1364 | 1366 | 1411 | 1525 | 3819 | 4025));
    told.then(|| error.message().to_owned())
}

/// The columns of a select of the records `t`, as texts: those that may be long cut after one character more than
/// `most`, which tells they were.
fn selected(table: &Table, most: Option<usize>) -> String {
    let texts = table.columns.iter().map(|column| {
        let sql = column.sql;
        match (&column.kind, most) {
            // A bit is a byte as a text, and a digit as a number.
            (Kind::Bool, _) => format!("cast(t.{sql} + 0 as char)"),
            (Kind::Text | Kind::Json, Some(most)) => format!("left(cast(t.{sql} as char), {})", most + 1),
            _ => format!("cast(t.{sql} as char)"),
        }
    });
    texts.collect::<Vec<_>>().join(", ")
}

/// Adds to `sql` the condition that keeps the record with `key`.
fn of_key(sql: &mut QueryBuilder<'static, MySql>, key: &Values) {
    for (n, (column, text)) in key.iter().enumerate() {
        sql.push(if n == 0 { " where " } else { " and " });
        sql.push(format!("t.{} = ", column.sql));
        compared(sql, column, text);
    }
}

/// Adds to `sql` the value `text` of `column`, to write.
fn bind(sql: &mut QueryBuilder<'static, MySql>, column: &Column, text: &Option<String>) {
    let Some(text) = text else {
        sql.push("null");
        return;
    };
    match column.kind {
        Kind::Bool => sql.push_bind(text == "true"),
        Kind::Integer => match (text.parse::<i64>(), text.parse::<u64>()) {
            (Ok(number), _) => sql.push_bind(number),
            (_, Ok(number)) => sql.push_bind(number),
            _ => sql.push_bind(text.clone()),
        },
        // The session is in UTC, and not every server reads the zone of a moment.
        Kind::Moment => match DateTime::parse_from_rfc3339(text) {
            Ok(moment) => {
                let moment = moment.with_timezone(&Utc);
                sql.push_bind(moment.format("%Y-%m-%d %H:%M:%S%.6f").to_string())
            }
            Err(_) => sql.push_bind(text.clone()),
        },
        _ => sql.push_bind(text.clone()),
    };
}

/// Adds to `sql` the value `text` of `column`, to compare it with: a number as one of its type, for the server compares
/// it with a text as an inexact one.
fn compared(sql: &mut QueryBuilder<'static, MySql>, column: &Column, text: &Option<String>) {
    let number = match (&column.kind, column.cast) {
        (Kind::Decimal, _) => "decimal(65, 30)",
        (Kind::Float, "float") => "float",
        (Kind::Float, _) => "double",
        _ => return bind(sql, column, text),
    };
    sql.push("cast(");
    bind(sql, column, text);
    sql.push(format!(" as {number})"));
}

/// The record of `row`, of the columns [`selected`] of `table`, given with at most `most` characters of a value.
fn record(table: &Table, row: &MySqlRow, most: usize) -> Result<Record, sqlx::Error> {
    let (mut shown, mut logged, mut key) = (Map::new(), Map::new(), Vec::new());
    for (n, column) in table.columns.iter().enumerate() {
        let text: Option<String> = row.try_get(n)?;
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

/// The value of `column` the database writes as `text`.
fn value(column: &Column, text: &str, most: usize) -> Value {
    match column.kind {
        Kind::Bool => json!(text != "0"),
        Kind::Integer | Kind::Float => serde_json::from_str(text).unwrap_or_else(|_| json!(text)),
        Kind::Json if text.chars().nth(most).is_none() => serde_json::from_str(text).unwrap_or_else(|_| json!(text)),
        Kind::Timestamp => json!(text.replacen(' ', "T", 1)),
        Kind::Moment => json!(format!("{}+00:00", text.replacen(' ', "T", 1))),
        _ => json!(text),
    }
}
