//! How the MCP server reads and writes the tables: the SQL of PostgreSQL.

use sqlx::error::DatabaseError;
use sqlx::postgres::{PgPool, PgRow, Postgres};
use sqlx::{PgConnection, QueryBuilder, Row, Transaction};

use super::{Change, Column, Kind, Listed, MAX_LISTED, MAX_READ, Record, Table, Values};

/// The pool the server takes its connections from, of the application's `pool`.
pub(super) fn pool(pool: &PgPool) -> PgPool {
    pool.clone()
}

/// Begins a transaction of a tool, which only `reads` or writes too.
pub(super) async fn begin(pool: &PgPool, reads: bool) -> Result<Transaction<'static, Postgres>, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    if reads {
        sqlx::query("set transaction read only")
            .execute(&mut *transaction)
            .await?;
    }
    sqlx::query("set local statement_timeout = '10s'")
        .execute(&mut *transaction)
        .await?;
    Ok(transaction)
}

/// The record of `table` with `key`; if it is to be `kept`, no one else changes it until the transaction ends.
pub(super) async fn find(
    connection: &mut PgConnection,
    table: &Table,
    key: &Values,
    kept: bool,
) -> Result<Option<Record>, sqlx::Error> {
    let mut sql = QueryBuilder::new(format!("select {} from {} t", selected(table, MAX_READ), table.sql));
    of_key(&mut sql, key);
    if kept {
        sql.push(" for update of t");
    }
    let row = sql.build().fetch_optional(connection).await?;
    row.as_ref().map(record).transpose()
}

/// Creates the record of `table` with `values`, and gives it.
pub(super) async fn insert(
    connection: &mut PgConnection,
    table: &Table,
    values: &Values,
) -> Result<Record, sqlx::Error> {
    let mut sql = QueryBuilder::new(format!("with w as (insert into {}", table.sql));
    if values.is_empty() {
        sql.push(" default values");
    } else {
        let names: Vec<&str> = values.iter().map(|(column, _)| column.sql).collect();
        sql.push(format!(" ({}) values (", names.join(", ")));
        for (n, (column, text)) in values.iter().enumerate() {
            if n > 0 {
                sql.push(", ");
            }
            bind(&mut sql, column, text);
        }
        sql.push(")");
    }
    sql.push(format!(" returning *) select {} from w t", selected(table, MAX_READ)));
    record(&sql.build().fetch_one(connection).await?)
}

/// Gives `values` to the record of `table` with `key`, and gives it.
pub(super) async fn update(
    connection: &mut PgConnection,
    table: &Table,
    key: &Values,
    values: &Values,
) -> Result<Option<Record>, sqlx::Error> {
    let mut sql = QueryBuilder::new(format!("with w as (update {} as t set ", table.sql));
    for (n, (column, text)) in values.iter().enumerate() {
        sql.push(if n > 0 { ", " } else { "" });
        sql.push(format!("{} = ", column.sql));
        bind(&mut sql, column, text);
    }
    of_key(&mut sql, key);
    sql.push(format!(" returning t.*) select {} from w t", selected(table, MAX_READ)));
    let row = sql.build().fetch_optional(connection).await?;
    row.as_ref().map(record).transpose()
}

/// Deletes the record of `table` with `key`; whether there was one.
pub(super) async fn delete(connection: &mut PgConnection, table: &Table, key: &Values) -> Result<bool, sqlx::Error> {
    let mut sql = QueryBuilder::new(format!("delete from {} as t", table.sql));
    of_key(&mut sql, key);
    Ok(sql.build().execute(connection).await?.rows_affected() == 1)
}

/// The records of `table` that `listed` asks for.
pub(super) async fn list(
    connection: &mut PgConnection,
    table: &Table,
    listed: Listed,
) -> Result<Vec<Record>, sqlx::Error> {
    let selected = selected(table, MAX_LISTED);
    let mut sql = QueryBuilder::new(format!("select {selected} from {} t where true", table.sql));
    if let Some(pattern) = &listed.search {
        sql.push(" and (false");
        for column in table.columns.iter().filter(|column| matches!(column.kind, Kind::Text)) {
            sql.push(format!(" or t.{}::text ilike ", column.sql));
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
            bind(&mut sql, column, text);
        }
    }
    let order: Vec<String> = table.ordered().map(|column| format!("t.{}", column.sql)).collect();
    if !order.is_empty() {
        sql.push(format!(" order by {}", order.join(", ")));
    }
    sql.push(format!(" limit {} offset {}", listed.limit, listed.offset));
    let rows = sql.build().fetch_all(connection).await?;
    rows.iter().map(record).collect()
}

/// Writes `change` of a record of `table` by an agent of `role` into the audit log.
pub(super) async fn log(
    connection: &mut PgConnection,
    role: &str,
    table: &Table,
    change: Change<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "insert into {} (changed_at, changed_by, changed_table, changed_key, action, before, after) \
         values (cast(current_timestamp as text), $1, $2, $3, $4, $5, $6)",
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
    match error.code().as_deref() {
        // Wrong values, broken constraints, and what a trigger raises.
        Some(code) if code.starts_with("22") || code.starts_with("23") || code == "P0001" => {
            Some(error.message().to_owned())
        }
        Some("57014") => Some("the database took too long".to_owned()),
        _ => None,
    }
}

/// The columns of a select of the records `t`: each as the agent reads it, `shown`, its values cut after `most`
/// characters; as the audit log keeps it, `logged`; and its key as the log writes it, `key`.
fn selected(table: &Table, most: usize) -> String {
    let shown: Vec<String> = table.columns.iter().map(|column| shown(column, most)).collect();
    let logged: Vec<String> = table
        .columns
        .iter()
        .map(|column| format!("t.{0}::text as {0}", column.sql))
        .collect();
    let key: Vec<String> = table
        .keys()
        .map(|column| {
            let text = format!("t.{}::text", column.sql);
            if table.keys().count() > 1 {
                format!(r"replace(replace({text}, '\', '\\'), ',', '\,')")
            } else {
                text
            }
        })
        .collect();
    let key = if key.is_empty() { "''".to_owned() } else { key.join(" || ',' || ") };
    format!(
        "(select to_jsonb(r) from (select {}) r) as shown, \
         (select to_jsonb(r) from (select {}) r)::text as logged, {key} as key",
        shown.join(", "),
        logged.join(", ")
    )
}

/// The value of `column` of the record `t`, cut after one character more than `most`, which tells it was.
fn shown(column: &Column, most: usize) -> String {
    let (sql, most) = (column.sql, most + 1);
    match column.kind {
        Kind::Text => format!("left(t.{sql}::text, {most}) as {sql}"),
        Kind::Decimal => format!("t.{sql}::text as {sql}"),
        Kind::Json => format!(
            "case when length(t.{sql}::text) >= {most} then to_jsonb(left(t.{sql}::text, {most})) \
             else to_jsonb(t.{sql}) end as {sql}"
        ),
        _ => format!("t.{sql} as {sql}"),
    }
}

/// Adds to `sql` the condition that keeps the record with `key`.
fn of_key(sql: &mut QueryBuilder<'static, Postgres>, key: &Values) {
    for (n, (column, text)) in key.iter().enumerate() {
        sql.push(if n == 0 { " where " } else { " and " });
        sql.push(format!("t.{} = ", column.sql));
        bind(sql, column, text);
    }
}

/// Adds to `sql` the value `text` of `column`.
fn bind(sql: &mut QueryBuilder<'static, Postgres>, column: &Column, text: &Option<String>) {
    sql.push("cast(");
    sql.push_bind(text.clone());
    sql.push(format!("::text as {})", column.cast));
}

/// The record of `row`, of the columns [`selected`].
fn record(row: &PgRow) -> Result<Record, sqlx::Error> {
    Ok(Record {
        shown: row.try_get("shown")?,
        logged: row.try_get("logged")?,
        key: row.try_get("key")?,
    })
}
