//! Saved views of CRUD panels in a table of SQLite (#903), in memory, through the feature `sqlx`.

use antilia_widgets::crud::{MOST_LISTED, SavedView, SqlViewStore, ViewStore};
use bails::data::{Filters, Sort};
use bails_sqlx::Sqlite;
use bails_sqlx::sqlx::{self, SqlitePool, sqlite::SqlitePoolOptions};
use bails_sqlx::views::saved_view_table;

fn view(id: u32, owner: &str, name: &str, shared: bool) -> SavedView {
    serde_json::from_value(serde_json::json!({
        "id": format!("{id:032x}"),
        "panel": "items",
        "owner": owner,
        "name": name,
        "shared": shared,
        "search": "anvil",
        "filters": Filters::new().with_text("anvil"),
        "sort": Sort::ascending("price"),
        "columns": null,
    }))
    .expect("a saved view")
}

async fn database() -> SqlitePool {
    // One connection, so the database in memory stays as long as the pool.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await
        .expect("SQLite opens");
    sqlx::query(sqlx::AssertSqlSafe(saved_view_table::<Sqlite>("saved_view")))
        .execute(&pool)
        .await
        .expect("the table is created");
    pool
}

#[tokio::test]
async fn views_are_kept_in_a_table_and_read_back_whole() {
    let pool = database().await;
    let store = SqlViewStore::<Sqlite>::new(pool.clone(), "saved_view");
    let mine = view(1, "ada", "Mine", false);
    store.put(mine.clone()).await.unwrap();
    store.put(view(2, "bob", "Bob's", true)).await.unwrap();
    store.put(view(3, "bob", "Bob's own", false)).await.unwrap();

    assert_eq!(store.find("items", mine.id()).await.unwrap(), Some(mine.clone()));
    assert_eq!(store.find("other", mine.id()).await.unwrap(), None);
    let names = |views: Vec<SavedView>| views.iter().map(|view| view.name().to_owned()).collect::<Vec<_>>();
    assert_eq!(
        names(store.list("items", Some("ada")).await.unwrap()),
        ["Mine", "Bob's"]
    );
    assert_eq!(names(store.list("items", None).await.unwrap()), ["Bob's"]);

    let shared = view(1, "ada", "Mine, shared", true);
    store.put(shared.clone()).await.unwrap();
    assert_eq!(store.find("items", mine.id()).await.unwrap(), Some(shared));

    store.remove("items", mine.id()).await.unwrap();
    assert_eq!(store.find("items", mine.id()).await.unwrap(), None);

    sqlx::query("INSERT INTO saved_view VALUES ('items', 'broken', 'ada', 'Broken', 1, 'not JSON')")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        names(store.list("items", Some("ada")).await.unwrap()),
        ["Bob's"],
        "a row it cannot read is left out"
    );
    assert_eq!(store.find("items", "broken").await.unwrap(), None);
}

#[tokio::test]
async fn a_panel_lists_at_most_its_limit_the_users_first() {
    let store = SqlViewStore::<Sqlite>::new(database().await, "saved_view");
    for n in 0..=MOST_LISTED as u32 {
        store
            .put(view(100 + n, "bob", &format!("Shared {n:03}"), true))
            .await
            .unwrap();
    }
    store.put(view(1, "ada", "Zed, mine", false)).await.unwrap();
    let listed = store.list("items", Some("ada")).await.unwrap();
    assert_eq!(listed.len(), MOST_LISTED);
    assert_eq!(listed[0].name(), "Zed, mine");
}
