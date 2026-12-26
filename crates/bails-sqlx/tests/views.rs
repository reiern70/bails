//! The saved views of lists in a table of SQLite (#903), in memory: the suite of `suite/views.rs`.

#![cfg(feature = "sqlite")]

#[path = "suite/views.rs"]
mod suite;

use bails_sqlx::Sqlite;
use bails_sqlx::sqlx::sqlite::SqlitePoolOptions;
use bails_sqlx::views::{ViewTable, create_saved_views, saved_view_table};

#[tokio::test]
async fn the_views_in_a_table_of_sqlite_pass_the_suite() {
    // One connection, so the database in memory stays as long as the pool.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await
        .expect("SQLite opens");
    create_saved_views::<Sqlite>(&pool, "saved_view")
        .await
        .expect("the table is created");
    create_saved_views::<Sqlite>(&pool, "saved_view")
        .await
        .expect("the table is there already");

    suite::check(&ViewTable::<Sqlite>::new(pool, "saved_view")).await;
}

#[test]
#[should_panic(expected = "letters, digits and underscores")]
fn a_table_name_outside_letters_digits_and_underscores_panics() {
    let _ = saved_view_table::<Sqlite>("views; DROP TABLE x");
}
