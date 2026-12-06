//! The database store on SQLite, in a file of its own for each test (#15).

#![cfg(feature = "sqlite")]

use std::path::PathBuf;
use std::time::Duration;

use bails::session::{Forgotten, SessionStore};
use bails::state::{
    CachedStore, InstanceId, RenderKey, SessionId, SpentId, SpentSet, StateKey, StateStore, StateToken,
};
use bails_sqlx::sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};
use bails_sqlx::{DatabaseStoreLimits, SqliteStore};
use bails_test::stores::{SessionIdSuite, SessionStoreSuite, SpentSetSuite, StoreSuite};
use bytes::Bytes;

const HOUR: Duration = Duration::from_secs(3600);

/// A database in a file of its own, deleted when the test ends.
struct Database {
    path: PathBuf,
    pool: SqlitePool,
}

impl Database {
    async fn new() -> Self {
        let path = std::env::temp_dir().join(format!("bails-sqlx-{}.db", SessionId::generate().as_str()));
        let pool = Self::open(&path).await;
        Self { path, pool }
    }

    async fn open(path: &PathBuf) -> SqlitePool {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal);
        SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .expect("the database opens")
    }

    async fn store(&self) -> SqliteStore {
        let store = SqliteStore::new(self.pool.clone());
        store.create_table().await.unwrap();
        store
    }

    async fn rows(&self, table: &str) -> i64 {
        bails_sqlx::sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table}"))
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// The rows of the page states of `session`.
    async fn states(&self, session: &SessionId) -> i64 {
        bails_sqlx::sqlx::query_scalar("SELECT COUNT(*) FROM bails_state WHERE session_id = ?")
            .bind(session.as_str())
            .fetch_one(&self.pool)
            .await
            .unwrap()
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

fn render(session: &SessionId, instance: u64, id: u64) -> RenderKey {
    RenderKey {
        session: session.clone(),
        instance: InstanceId(instance),
        version: 0,
        render: id,
    }
}

fn key(session: &SessionId, instance: u64, version: u32) -> StateKey {
    StateKey {
        session: session.clone(),
        instance: InstanceId(instance),
        version,
    }
}

#[tokio::test]
async fn the_sqlite_store_passes_the_store_suite() {
    let database = Database::new().await;
    let store = database.store().await;

    let limits = DatabaseStoreLimits::default();
    StoreSuite::new(&store)
        .keeps_versions()
        .versions_per_page(limits.versions_per_page)
        .pages_per_session(limits.pages_per_session)
        .run()
        .await;
}

#[tokio::test]
async fn the_sqlite_store_passes_the_store_suite_with_tight_limits_in_a_table_of_its_own() {
    let database = Database::new().await;
    let store = SqliteStore::new(database.pool.clone())
        .table("page_states")
        .limits(DatabaseStoreLimits {
            pages_per_session: 2,
            versions_per_page: 2,
        });
    store.create_table().await.unwrap();

    StoreSuite::new(&store)
        .keeps_versions()
        .versions_per_page(2)
        .pages_per_session(2)
        .run()
        .await;
    assert!(database.rows("page_states").await > 0);
}

#[tokio::test]
async fn the_sqlite_store_with_a_cache_in_front_passes_the_store_suite() {
    let database = Database::new().await;
    let store = CachedStore::new(database.store().await);

    let limits = DatabaseStoreLimits::default();
    StoreSuite::new(&store)
        .keeps_versions()
        .versions_per_page(limits.versions_per_page)
        .pages_per_session(limits.pages_per_session)
        .run()
        .await;
}

#[tokio::test]
async fn the_sqlite_store_passes_the_session_store_suite() {
    let database = Database::new().await;
    let store = database.store().await;

    SessionStoreSuite::new(&store.sessions()).run().await;
    SessionIdSuite::new(store.sessions()).run().await;
}

#[tokio::test]
async fn the_sessions_live_in_a_table_of_their_own() {
    let database = Database::new().await;
    let store = SqliteStore::new(database.pool.clone()).session_table("visits");
    store.create_table().await.unwrap();
    let sessions = store.sessions();
    let id = SessionId::generate();

    sessions.save(&id, Bytes::from_static(b"visit"), HOUR).await.unwrap();
    store.remove_session(&id).await.unwrap();

    assert_eq!(
        database.rows("visits").await,
        1,
        "removing a session's page states keeps the session"
    );
    assert_eq!(sessions.load(&id, None).await.unwrap().unwrap(), "visit");
    sessions.remove(&id).await.unwrap();
    assert_eq!(database.rows("visits").await, 0);
}

#[tokio::test]
async fn creating_the_table_again_changes_nothing() {
    let database = Database::new().await;
    let store = database.store().await;
    let session = SessionId::generate();
    let token = store
        .save(&key(&session, 1, 1), Bytes::from_static(b"kept"), HOUR)
        .await
        .unwrap();

    store.create_table().await.unwrap();

    let stored = store.load(&session, &token).await.unwrap().unwrap();
    assert_eq!(stored.state, "kept");
}

#[tokio::test]
async fn the_states_survive_a_restart() {
    let database = Database::new().await;
    let session = SessionId::generate();
    let token = {
        let store = database.store().await;
        store
            .save(&key(&session, 1, 1), Bytes::from_static(b"kept"), HOUR)
            .await
            .unwrap()
    };
    database.pool.close().await;

    let store = SqliteStore::new(Database::open(&database.path).await);

    let stored = store.load(&session, &token).await.unwrap().unwrap();
    assert_eq!(stored.state, "kept");
}

#[tokio::test]
async fn the_cleanup_deletes_the_expired_states_sessions_and_renders_in_batches() {
    let database = Database::new().await;
    let store = database.store().await.cleanup_batch(3);
    let session = SessionId::generate();
    let expired: Vec<SessionId> = (0..4).map(|_| SessionId::generate()).collect();
    for id in &expired {
        store.sessions().save(id, Bytes::new(), Duration::ZERO).await.unwrap();
    }
    store
        .sessions()
        .save(&session, Bytes::from_static(b"visit"), HOUR)
        .await
        .unwrap();
    for instance in 1..=7 {
        store
            .save(&key(&session, instance, 1), Bytes::from_static(b"old"), Duration::ZERO)
            .await
            .unwrap();
    }
    let kept = store
        .save(&key(&session, 8, 1), Bytes::from_static(b"new"), HOUR)
        .await
        .unwrap();
    for id in 1..=5 {
        store.spend(&render(&session, 8, id), Duration::ZERO).await.unwrap();
    }
    store.spend(&render(&session, 8, 6), HOUR).await.unwrap();

    assert_eq!(store.clean_up().await.unwrap(), Some(7 + 4 + 5));

    assert_eq!(store.load(&session, &kept).await.unwrap().unwrap().state, "new");
    assert_eq!(store.clean_up().await.unwrap(), Some(0), "the lease went back");
    assert_eq!(database.rows("bails_state").await, 2, "the state kept, and the lease");
    assert_eq!(database.rows("bails_session").await, 1, "the session kept");
    assert_eq!(database.rows("bails_render").await, 1, "the render kept");
    let mut told = store.sessions().take_expired(10).await.unwrap();
    told.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    let mut expired: Vec<_> = expired.into_iter().map(|id| (id, Forgotten::Expired)).collect();
    expired.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    assert_eq!(
        told, expired,
        "the sessions the cleanup deleted are told as expired (#181)"
    );
    assert!(store.sessions().take_expired(10).await.unwrap().is_empty(), "once");
}

#[tokio::test]
async fn a_pages_spent_renders_go_with_it_and_with_its_session() {
    let database = Database::new().await;
    let store = database.store().await.limits(DatabaseStoreLimits {
        pages_per_session: 1,
        versions_per_page: 2,
    });
    let (ana, bea) = (SessionId::generate(), SessionId::generate());
    for session in [&ana, &bea] {
        store.save(&key(session, 1, 0), Bytes::new(), HOUR).await.unwrap();
        store.spend(&render(session, 1, 1), HOUR).await.unwrap();
    }
    assert_eq!(database.rows("bails_render").await, 2);

    store.save(&key(&ana, 2, 0), Bytes::new(), HOUR).await.unwrap();
    assert_eq!(
        database.rows("bails_render").await,
        1,
        "Ana's first page went, with its render"
    );

    store.remove_session(&bea).await.unwrap();
    assert_eq!(
        database.rows("bails_render").await,
        0,
        "Bea's session went, with its render"
    );
}

#[tokio::test]
async fn only_one_cleans_up_at_a_time() {
    let database = Database::new().await;
    let store = database.store().await;
    let other_server = SqliteStore::new(database.pool.clone());
    store
        .save(&key(&SessionId::generate(), 1, 1), Bytes::new(), Duration::ZERO)
        .await
        .unwrap();

    let (first, second) = tokio::join!(store.clean_up(), other_server.clean_up());

    let mut rounds = [first.unwrap(), second.unwrap()];
    rounds.sort();
    assert_eq!(rounds, [None, Some(1)]);
}

#[tokio::test]
async fn a_lease_left_by_a_server_that_stopped_is_taken_once_it_ended() {
    let database = Database::new().await;
    let store = database.store().await;
    bails_sqlx::sqlx::query(
        "INSERT INTO bails_state (session_id, instance, version, state, expires_at, saved_at) \
         VALUES ('bails:cleanup', 0, 0, x'', ?, 0)",
    )
    .bind(i64::MAX)
    .execute(&database.pool)
    .await
    .unwrap();
    assert_eq!(store.clean_up().await.unwrap(), None, "the lease is held");

    bails_sqlx::sqlx::query("UPDATE bails_state SET expires_at = 1 WHERE session_id = 'bails:cleanup'")
        .execute(&database.pool)
        .await
        .unwrap();

    assert_eq!(store.clean_up().await.unwrap(), Some(0));
}

#[tokio::test]
async fn the_cleanup_runs_on_its_own() {
    let database = Database::new().await;
    let store = database.store().await;
    let session = SessionId::generate();
    store
        .save(&key(&session, 1, 1), Bytes::new(), Duration::ZERO)
        .await
        .unwrap();
    // Expired long ago, whatever the clock reads when the cleanup runs.
    bails_sqlx::sqlx::query("UPDATE bails_state SET expires_at = 1 WHERE session_id = ?")
        .bind(session.as_str())
        .execute(&database.pool)
        .await
        .unwrap();

    let cleanup = store.spawn_cleanup(Duration::from_millis(20));
    // The table holds one row before the cleanup's first run too, the state: the cleanup has run once the state is
    // gone, and aborting it sooner can stop a run between taking its lease and deleting (#128).
    let mut left = 1;
    for _ in 0..250 {
        left = database.states(&session).await;
        if left == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    cleanup.abort();

    assert_eq!(left, 0, "the cleanup deleted the expired state");
    assert_eq!(database.rows("bails_state").await, 1, "only the lease is left");
}

#[tokio::test]
async fn a_session_id_too_long_for_the_table_is_refused() {
    let database = Database::new().await;
    let store = database.store().await;

    let error = store
        .save(&key(&SessionId::new("x".repeat(65)), 1, 1), Bytes::new(), HOUR)
        .await
        .unwrap_err();

    assert!(error.to_string().contains("up to 64 characters"), "{error}");
    let found = store
        .load(&SessionId::new("x".repeat(65)), &StateToken::new("1.1"))
        .await
        .unwrap();
    assert_eq!(found, None);
}

#[tokio::test]
#[should_panic(expected = "a table's name is letters, digits and underscores")]
async fn a_table_name_that_is_not_an_identifier_is_refused() {
    let pool = SqlitePoolOptions::new().connect_lazy("sqlite::memory:").unwrap();
    let _ = SqliteStore::new(pool).table("states; DROP TABLE users");
}

#[tokio::test]
async fn the_statements_for_migrations_name_the_table() {
    let pool = SqlitePoolOptions::new().connect_lazy("sqlite::memory:").unwrap();
    let store = SqliteStore::new(pool)
        .table("page_states")
        .render_table("page_renders")
        .spent_table("page_marks");

    let statements = store.create_table_statements();

    assert_eq!(statements.len(), 8);
    assert!(statements[0].starts_with("CREATE TABLE IF NOT EXISTS page_states ("));
    assert_eq!(
        statements[1],
        "CREATE INDEX IF NOT EXISTS page_states_expires_at ON page_states (expires_at)"
    );
    assert!(statements[2].starts_with("CREATE TABLE IF NOT EXISTS bails_session ("));
    assert!(statements[4].starts_with("CREATE TABLE IF NOT EXISTS page_renders ("));
    assert_eq!(
        statements[5],
        "CREATE INDEX IF NOT EXISTS page_renders_expires_at ON page_renders (expires_at)"
    );
    assert!(statements[6].starts_with("CREATE TABLE IF NOT EXISTS page_marks ("));
    assert_eq!(
        statements[7],
        "CREATE INDEX IF NOT EXISTS page_marks_expires_at ON page_marks (expires_at)"
    );
}

#[tokio::test]
#[should_panic(expected = "a table's name is letters, digits and underscores")]
async fn a_spent_table_name_that_is_not_an_identifier_is_refused() {
    let pool = SqlitePoolOptions::new().connect_lazy("sqlite::memory:").unwrap();
    let _ = SqliteStore::new(pool).spent_table("marks (spent_id) VALUES ('x'); --");
}

#[tokio::test]
async fn the_spent_set_passes_its_suite_on_two_servers() {
    let database = Database::new().await;
    let store = database.store().await;
    // Another server: another pool on the same database.
    let other = SqliteStore::new(Database::open(&database.path).await);

    SpentSetSuite::new(&store.spent_set())
        .other_server(&other.spent_set())
        .run()
        .await;
    assert!(database.rows("bails_spent").await > 0);
}

#[tokio::test]
async fn the_spent_set_keeps_its_marks_in_a_table_of_its_own_and_the_cleanup_deletes_the_expired() {
    let database = Database::new().await;
    let store = SqliteStore::new(database.pool.clone()).spent_table("marks");
    store.create_table().await.unwrap();
    let set = store.spent_set();
    let mark = |n: u8| SpentId::new(format!("{n:032x}")).unwrap();

    for n in 0..3 {
        assert!(set.spend(&mark(n), Duration::ZERO).await.unwrap());
    }
    assert!(set.spend(&mark(9), HOUR).await.unwrap());
    set.note(&mark(9), Bytes::from_static(b"made"), HOUR).await.unwrap();
    assert_eq!(database.rows("marks").await, 4);

    assert_eq!(store.clean_up().await.unwrap(), Some(3));
    assert_eq!(database.rows("marks").await, 1);
    assert_eq!(set.noted(&mark(9)).await.unwrap().as_deref(), Some(&b"made"[..]));
    // The table holds the marks and the sealed notes alone.
    let ids: Vec<String> = bails_sqlx::sqlx::query_scalar("SELECT spent_id FROM marks")
        .fetch_all(&database.pool)
        .await
        .unwrap();
    assert_eq!(ids, [mark(9).as_str()]);
}
