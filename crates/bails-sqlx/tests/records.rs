//! Records in a table of SQLite (#155), in memory: the suite of `suite/records.rs`.

#![cfg(feature = "sqlite")]

#[path = "suite/records.rs"]
mod suite;

use std::sync::Arc;

use bails_sqlx::Sqlite;
use bails_sqlx::records::{SqlRecords, Table, TableRecord, Values};
use bails_sqlx::sqlx::sqlite::{SqlitePoolOptions, SqliteRow};
use bails_sqlx::sqlx::{self, FromRow, Row};
use suite::{Note, Ops, owner};

impl FromRow<'_, SqliteRow> for Note {
    fn from_row(row: &SqliteRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            text: row.try_get("text")?,
            rank: row.try_get("rank")?,
        })
    }
}

impl TableRecord<sqlx::Sqlite> for Note {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Sqlite>) {
        values.add(self.text.as_str()).add(self.rank);
    }
}

#[tokio::test]
async fn the_records_in_a_table_of_sqlite_pass_the_suite() {
    // One connection, so the database in memory stays as long as the pool.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await
        .expect("SQLite opens");
    sqlx::query(
        "CREATE TABLE note (id INTEGER PRIMARY KEY, version BIGINT NOT NULL, owner BIGINT NOT NULL, \
         text TEXT NOT NULL, rank BIGINT NOT NULL)",
    )
    .execute(&pool)
    .await
    .expect("the table is created");

    let table = Table::new("note")
        .columns(["text", "rank"])
        .searched(["text"])
        .sort("rank", "rank");
    let scoped: SqlRecords<Sqlite, Note> = SqlRecords::new(pool.clone(), table.clone()).scope("owner", owner);
    let everyone: SqlRecords<Sqlite, Note> = SqlRecords::new(pool, table);
    suite::check(Arc::new(scoped) as Arc<dyn Ops>, Arc::new(everyone)).await;
}

#[test]
#[should_panic(expected = "letters, digits and underscores")]
fn a_column_is_a_name_never_sql() {
    let _ = Table::new("note").sort("rank", "rank; DROP TABLE note");
}
