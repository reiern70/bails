//! The saved views of panels in a table of SQLite (#903), in memory: the suite of `suite/views.rs`.

#[path = "suite/views.rs"]
mod suite;

use bails_sqlx::Sqlite;
use bails_sqlx::sqlx;
use bails_sqlx::sqlx::sqlite::SqlitePoolOptions;
use bails_sqlx::views::{SqlViewStore, saved_view_table};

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
    sqlx::query(&saved_view_table::<Sqlite>("saved_view"))
        .execute(&pool)
        .await
        .expect("the table is created");

    suite::check(&SqlViewStore::<Sqlite>::new(pool.clone(), "saved_view")).await;

    sqlx::query("INSERT INTO saved_view VALUES ('people', 'broken', 'ada', 'Broken', 1, 'not JSON')")
        .execute(&pool)
        .await
        .unwrap();
    let store = SqlViewStore::<Sqlite>::new(pool, "saved_view");
    assert_eq!(
        listed_names(&store).await,
        ["Bob's"],
        "a row it cannot read is left out"
    );
}

async fn listed_names(store: &SqlViewStore<Sqlite>) -> Vec<String> {
    use antilia_widgets::crud::ViewStore;
    store
        .list("people", Some("ada"))
        .await
        .unwrap()
        .iter()
        .map(|view| view.name().to_owned())
        .collect()
}

#[test]
#[should_panic(expected = "letters, digits and underscores")]
fn a_table_name_outside_letters_digits_and_underscores_panics() {
    let _ = saved_view_table::<Sqlite>("views; DROP TABLE x");
}
