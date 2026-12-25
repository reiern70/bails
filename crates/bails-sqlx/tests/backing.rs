//! The database backing on SQLite (#568), in a file of its own for each test.

#![cfg(feature = "sqlite")]

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use bails::state::{Backing, BackingLimits, InstanceId, Record, SessionId, Spending, StateKey};
use bails_sqlx::SqliteBacking;
use bails_sqlx::sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};
use bails_test::backings::{BackingSuite, backed_store_suite, restart};
use bytes::Bytes;

const HOUR_MS: i64 = 3_600_000;

/// The limits the backing suite checks.
const LIMITS: BackingLimits = BackingLimits {
    pages_per_session: 3,
    versions_per_page: 3,
};

/// The `version` of the page `instance`, written as its page's `version`th, expiring in an hour and `more` milliseconds.
fn record(session: &SessionId, instance: u64, version: u32, more: i64) -> Record {
    let now = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis()).unwrap();
    Record {
        key: StateKey {
            session: session.clone(),
            instance: InstanceId(instance),
            version,
            tab: None,
        },
        state: Bytes::from_static(b"state"),
        expires: u64::try_from(now + HOUR_MS + more).unwrap(),
        spending: Spending {
            stamp: u64::from(version),
            ..Spending::default()
        },
    }
}

/// A database in a file of its own, deleted when the test ends.
struct Database {
    path: PathBuf,
    pool: SqlitePool,
}

impl Database {
    async fn new() -> Self {
        let path = std::env::temp_dir().join(format!("bails-backing-{}.db", SessionId::generate().as_str()));
        let options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal);
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .expect("the database opens");
        Self { path, pool }
    }

    /// The rows of `session`.
    async fn rows(&self, session: &SessionId) -> i64 {
        bails_sqlx::sqlx::query_scalar("SELECT COUNT(*) FROM bails_backing WHERE session_id = ?")
            .bind(session.as_str())
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn backing(&self) -> SqliteBacking {
        let backing = SqliteBacking::new(self.pool.clone());
        backing.create_table().await.unwrap();
        backing
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let mut path = self.path.clone().into_os_string();
            path.push(suffix);
            let _ = std::fs::remove_file(path);
        }
    }
}

#[tokio::test]
async fn the_sqlite_backing_passes_the_backing_suite() {
    let database = Database::new().await;

    let backing = database.backing().await.limits(LIMITS);

    BackingSuite::new(&backing)
        .versions_per_page(LIMITS.versions_per_page)
        .pages_per_session(LIMITS.pages_per_session)
        .run()
        .await;
}

#[tokio::test]
async fn the_store_backed_on_sqlite_passes_the_store_suite() {
    let database = Database::new().await;

    backed_store_suite(database.backing().await).await;
}

#[tokio::test]
async fn after_a_restart_the_pages_on_sqlite_are_found_and_their_renders_stay_spent() {
    let database = Database::new().await;

    restart(database.backing().await, database.backing().await).await;
}

#[tokio::test]
async fn the_sqlite_backing_keeps_a_row_for_each_version_and_one_for_each_page() {
    let database = Database::new().await;
    let backing = database.backing().await.limits(BackingLimits {
        pages_per_session: 2,
        versions_per_page: 2,
    });
    let session = SessionId::generate();
    for version in 1..=3 {
        backing.write(record(&session, 1, version, 0)).await.unwrap();
    }
    assert_eq!(database.rows(&session).await, 3);

    // Each lasts a second longer than the one before, as pages written in the same millisecond have no oldest.
    for (instance, later) in [(2, 1_000), (3, 2_000)] {
        backing.write(record(&session, instance, 1, later)).await.unwrap();
    }
    assert_eq!(database.rows(&session).await, 4);

    backing.write(record(&session, 4, 1, -HOUR_MS)).await.unwrap();
    assert_eq!(database.rows(&session).await, 4);
    backing.clean_up().await.unwrap();
    assert_eq!(database.rows(&session).await, 2);

    backing.remove_session(&session).await.unwrap();
    assert_eq!(database.rows(&session).await, 0);
}

#[tokio::test]
async fn a_table_of_its_own_is_named_in_its_statements() {
    let pool = SqlitePoolOptions::new().connect_lazy("sqlite::memory:").unwrap();
    let backing = SqliteBacking::new(pool).table("pages");

    assert!(
        backing
            .create_table_statements()
            .iter()
            .all(|statement| statement.contains(" pages ") || statement.contains(" pages("))
    );
}

#[tokio::test]
#[should_panic(expected = "a table's name is letters, digits and underscores")]
async fn a_table_whose_name_is_not_a_plain_word_is_refused() {
    let pool = SqlitePoolOptions::new().connect_lazy("sqlite::memory:").unwrap();
    let _ = SqliteBacking::new(pool).table("pages; DROP TABLE x");
}
