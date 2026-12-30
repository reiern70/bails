//! The database store on SQLite, in a file of its own for each test (#15).

#![cfg(feature = "sqlite")]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bails::session::{Forgotten, SessionStore};
use bails::state::{
    CachedStore, InstanceId, RENDER_SLOTS, RenderKey, SessionId, Spend, SpentId, SpentSet, StateKey, StateStore,
    StateToken, render_id,
};
use bails_sqlx::sqlx::Connection;
use bails_sqlx::sqlx::sqlite::{
    SqliteConnectOptions, SqliteConnection, SqliteJournalMode, SqlitePool, SqlitePoolOptions,
};
use bails_sqlx::{DatabaseStoreLimits, SqliteStore};
use bails_test::stores::{SessionIdSuite, SessionStoreSuite, SpentSetSuite, StoreSuite, causes};
use bytes::Bytes;

const HOUR: Duration = Duration::from_secs(3600);

/// A database in a file of its own, deleted when the test ends.
struct Database {
    path: PathBuf,
    options: SqliteConnectOptions,
    pool: SqlitePool,
}

impl Database {
    /// In WAL mode, on a pool of 4 connections with `sqlx`'s busy timeout, 5 seconds.
    async fn new() -> Self {
        let path = Self::new_path();
        let options = Self::options(&path);
        let pool = Self::pool(options.clone(), 4).await;
        Self { path, options, pool }
    }

    /// In the journal mode `journal`, on a pool of `connections` that wait `busy` for a lock, at most, before SQLite
    /// answers that the database is busy.
    async fn busy(journal: SqliteJournalMode, connections: u32, busy: Duration) -> Self {
        let path = Self::new_path();
        let options = Self::options(&path).journal_mode(journal).busy_timeout(busy);
        let pool = Self::pool(options.clone(), connections).await;
        Self { path, options, pool }
    }

    fn new_path() -> PathBuf {
        std::env::temp_dir().join(format!("bails-sqlx-{}.db", SessionId::generate().as_str()))
    }

    fn options(path: &PathBuf) -> SqliteConnectOptions {
        SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
    }

    async fn pool(options: SqliteConnectOptions, connections: u32) -> SqlitePool {
        SqlitePoolOptions::new()
            .max_connections(connections)
            .connect_with(options)
            .await
            .expect("the database opens")
    }

    async fn open(path: &PathBuf) -> SqlitePool {
        Self::pool(Self::options(path), 4).await
    }

    /// A connection of its own, as another process would have.
    async fn another_connection(&self) -> SqliteConnection {
        SqliteConnection::connect_with(&self.options)
            .await
            .expect("the database opens")
    }

    async fn store(&self) -> SqliteStore {
        let store = SqliteStore::new(self.pool.clone());
        store.create_table().await.unwrap();
        store
    }

    async fn rows(&self, table: &str) -> i64 {
        bails_sqlx::sqlx::query_scalar(bails_sqlx::sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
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
        tab: None,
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
    SessionStoreSuite::new(&store.sessions()).finding().await;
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

/// The render `id` of `version` of page 1 of `session`.
fn of(session: &SessionId, version: u32, id: u64) -> RenderKey {
    RenderKey {
        version,
        ..render(session, 1, id)
    }
}

/// The version rendered that the renders' row of the id `id` keeps, if there is one (#390).
async fn rendered(database: &Database, id: u64) -> Option<Option<i64>> {
    bails_sqlx::sqlx::query_scalar("SELECT rendered FROM bails_render WHERE render_id = ?")
        .bind(i64::from_ne_bytes(id.to_ne_bytes()))
        .fetch_optional(&database.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_render_whose_id_a_render_of_another_version_holds_takes_the_next_slot() {
    let database = Database::new().await;
    let store = database.store().await;
    let session = SessionId::generate();
    let id = render_id(1_780_000_000_000, 9);
    let (older, newer) = (of(&session, 3, id), of(&session, 8, id));

    assert_eq!(store.spend(&older, HOUR).await.unwrap(), Spend::First { version: 4 });
    assert_eq!(store.spend(&newer, HOUR).await.unwrap(), Spend::First { version: 9 });

    assert_eq!(rendered(&database, older.slot(0)).await, Some(Some(3)));
    assert_eq!(rendered(&database, newer.slot(1)).await, Some(Some(8)));
    assert_eq!(database.rows("bails_render").await, 2);
    for (render, version) in [(&older, 4), (&newer, 9)] {
        assert!(matches!(
            store.spend(render, HOUR).await.unwrap(),
            Spend::Spent { version: named, .. } if named == version
        ));
    }

    // The newer one's event kept its version: its row in the second slot notes it, the older one's is left.
    store.save(&key(&session, 1, 8), Bytes::new(), HOUR).await.unwrap();
    let kept = store.keep(&newer, &StateToken::new("1.8"), HOUR).await.unwrap();
    assert_eq!(kept.map(|token| token.as_str().to_owned()).as_deref(), Some("1.8"));
    assert!(matches!(
        store.spend(&newer, HOUR).await.unwrap(),
        Spend::Spent { version: 8, .. }
    ));
    assert!(matches!(
        store.spend(&older, HOUR).await.unwrap(),
        Spend::Spent { version: 4, .. }
    ));
}

#[tokio::test]
async fn a_render_whose_every_slot_renders_of_other_versions_hold_clashes_and_spends_nothing() {
    let database = Database::new().await;
    let store = database.store().await;
    let session = SessionId::generate();
    let crowded = of(&session, 1, render_id(1_780_000_000_000, 9));
    for slot in 0..RENDER_SLOTS {
        let holder = of(&session, 100 + slot, crowded.slot(slot));
        assert!(matches!(store.spend(&holder, HOUR).await.unwrap(), Spend::First { .. }));
    }

    assert_eq!(store.spend(&crowded, HOUR).await.unwrap(), Spend::Clashed);
    assert_eq!(store.spend(&crowded, HOUR).await.unwrap(), Spend::Clashed, "still");
    assert_eq!(
        database.rows("bails_render").await,
        i64::from(RENDER_SLOTS),
        "a row went in"
    );
    // The holders are as they were.
    assert!(matches!(
        store.spend(&of(&session, 100, crowded.slot(0)), HOUR).await.unwrap(),
        Spend::Spent { version: 101, .. }
    ));
}

#[tokio::test]
async fn a_renders_row_without_its_version_as_an_older_bails_wrote_it_is_taken_as_any_versions() {
    // In a rolling deploy, after `ALTER TABLE bails_render ADD COLUMN rendered BIGINT` and before every server runs
    // the new version: a server of the version before spends a render without `rendered` (#390).
    let database = Database::new().await;
    let session = SessionId::generate();
    bails_sqlx::sqlx::query(
        "CREATE TABLE bails_render (session_id VARCHAR(64) NOT NULL, instance BIGINT NOT NULL, \
         render_id BIGINT NOT NULL, version BIGINT NOT NULL, expires_at BIGINT NOT NULL, kept BIGINT, \
         PRIMARY KEY (session_id, instance, render_id), UNIQUE (session_id, instance, version))",
    )
    .execute(&database.pool)
    .await
    .unwrap();
    let id = render_id(1_780_000_000_000, 9);
    let expires = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis()).unwrap() + 60_000;
    bails_sqlx::sqlx::query(
        "INSERT INTO bails_render (session_id, instance, render_id, version, expires_at) VALUES (?, 1, ?, 7, ?)",
    )
    .bind(session.as_str())
    .bind(i64::from_ne_bytes(id.to_ne_bytes()))
    .bind(expires)
    .execute(&database.pool)
    .await
    .unwrap();
    bails_sqlx::sqlx::query("ALTER TABLE bails_render ADD COLUMN rendered BIGINT")
        .execute(&database.pool)
        .await
        .unwrap();
    let store = database.store().await;

    for version in [3, 6] {
        assert!(
            matches!(
                store.spend(&of(&session, version, id), HOUR).await.unwrap(),
                Spend::Spent { version: 7, .. }
            ),
            "a render of version {version}"
        );
    }
    let next = store.spend(&of(&session, 6, id + 1), HOUR).await.unwrap();
    assert_eq!(next, Spend::First { version: 8 });
    assert_eq!(rendered(&database, id + 1).await, Some(Some(6)));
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

/// Runs `write` while another connection holds the database's lock for 150 ms, past the pool's busy timeout.
async fn while_held<T>(database: &Database, write: impl Future<Output = T>) -> T {
    let mut other = database.another_connection().await;
    bails_sqlx::sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut other)
        .await
        .unwrap();
    let held = async {
        tokio::time::sleep(Duration::from_millis(150)).await;
        // Nothing written: the lock goes at once, however busy the disk.
        bails_sqlx::sqlx::query("ROLLBACK").execute(&mut other).await.unwrap();
    };
    let ((), written) = tokio::join!(held, write);
    written
}

/// Statements SQLite refuses as busy run again (#254): a save, a spend, a keep, a session's save and a mark's spend
/// each wait out another connection that holds the database's lock past the pool's busy timeout, 100 ms, but not
/// past the store's tries.
#[tokio::test]
async fn writes_wait_out_a_lock_held_past_the_busy_timeout() {
    let database = Database::busy(SqliteJournalMode::Wal, 4, Duration::from_millis(100)).await;
    let store = database.store().await;
    let session = SessionId::generate();
    store
        .save(&key(&session, 1, 0), Bytes::from_static(b"zero"), HOUR)
        .await
        .unwrap();
    let failed = |what: &str, error: bails::Error| -> ! { panic!("{what} failed: {}", causes(&error)) };

    let saved = while_held(
        &database,
        store.save(&key(&session, 2, 0), Bytes::from_static(b"two"), HOUR),
    )
    .await;
    let saved = saved.unwrap_or_else(|error| failed("the save", error));
    assert_eq!(saved.as_str(), "2.0");
    let spent = while_held(&database, store.spend(&render(&session, 1, 1), HOUR)).await;
    let spent = spent.unwrap_or_else(|error| failed("the spend", error));
    assert_eq!(spent, Spend::First { version: 1 });
    let kept = while_held(
        &database,
        store.keep(&render(&session, 1, 2), &StateToken::new("1.0"), HOUR),
    )
    .await;
    let kept = kept.unwrap_or_else(|error| failed("the keep", error));
    assert_eq!(kept.map(|token| token.as_str().to_owned()).as_deref(), Some("1.0"));
    let sessions = store.sessions();
    let session_saved = while_held(&database, sessions.save(&session, Bytes::from_static(b"visit"), HOUR)).await;
    session_saved.unwrap_or_else(|error| failed("the session's save", error));
    let spent_set = store.spent_set();
    let mark = SpentId::new("7".repeat(32)).unwrap();
    let marked = while_held(&database, spent_set.spend(&mark, HOUR)).await;
    assert!(marked.unwrap_or_else(|error| failed("the mark's spend", error)));
}

/// A statement SQLite still refuses as busy after the store's tries fails with SQLite's answer as its cause, and
/// changed nothing (#254): the render it was spending is spent first, once, when the database is free.
#[tokio::test]
async fn a_spend_still_refused_as_busy_spent_nothing() {
    let database = Database::busy(SqliteJournalMode::Wal, 4, Duration::from_millis(20)).await;
    let store = database.store().await;
    let session = SessionId::generate();
    store
        .save(&key(&session, 1, 0), Bytes::from_static(b"zero"), HOUR)
        .await
        .unwrap();

    let mut other = database.another_connection().await;
    bails_sqlx::sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut other)
        .await
        .unwrap();
    let refused = store.spend(&render(&session, 1, 1), HOUR).await;
    bails_sqlx::sqlx::query("COMMIT").execute(&mut other).await.unwrap();

    let error = refused.expect_err("a spend while another holds the lock past the tries fails");
    assert!(causes(&error).contains("database is locked"), "{}", causes(&error));
    assert_eq!(database.rows("bails_render").await, 0);
    assert_eq!(
        store.spend(&render(&session, 1, 1), HOUR).await.unwrap(),
        Spend::First { version: 1 }
    );
    assert!(matches!(
        store.spend(&render(&session, 1, 1), HOUR).await.unwrap(),
        Spend::Spent { version: 1, .. }
    ));
}

/// A spend whose commit fails is an error, never a first spend without its row (#362). In the rollback journal's
/// mode a commit waits for the readers to let go, and SQLite rolls the spend back when one keeps reading past the
/// busy timeout: the store reads each statement to its end, so it sees that, where it took the version the statement
/// gave before its end, and spent the render first again on the next spend, which ran its event twice. Once the
/// reader is done, the render is spent first, once.
#[tokio::test]
async fn a_spend_whose_commit_fails_spent_nothing() {
    let database = Database::busy(SqliteJournalMode::Delete, 4, Duration::from_millis(20)).await;
    let store = database.store().await;
    let session = SessionId::generate();
    store
        .save(&key(&session, 1, 0), Bytes::from_static(b"zero"), HOUR)
        .await
        .unwrap();

    let mut reader = database.another_connection().await;
    bails_sqlx::sqlx::query("BEGIN").execute(&mut reader).await.unwrap();
    let _: i64 = bails_sqlx::sqlx::query_scalar("SELECT COUNT(*) FROM bails_render")
        .fetch_one(&mut reader)
        .await
        .unwrap();
    let refused = store.spend(&render(&session, 1, 7), HOUR).await;
    let rows = database.rows("bails_render").await;
    bails_sqlx::sqlx::query("COMMIT").execute(&mut reader).await.unwrap();

    match refused {
        Err(error) => assert!(causes(&error).contains("database is locked"), "{}", causes(&error)),
        Ok(spend) => panic!("a spend whose commit failed answered {spend:?}, with {rows} rows in the renders' table"),
    }
    assert_eq!(rows, 0);
    assert_eq!(
        store.spend(&render(&session, 1, 7), HOUR).await.unwrap(),
        Spend::First { version: 1 }
    );
    assert!(matches!(
        store.spend(&render(&session, 1, 7), HOUR).await.unwrap(),
        Spend::Spent { version: 1, .. }
    ));
}

/// What the rounds of the stress test found.
#[derive(Default)]
struct Found {
    /// The rounds, in WAL mode and in the rollback journal's.
    rounds: [usize; 2],
    /// The operations, in WAL mode and in the rollback journal's.
    operations: [usize; 2],
    /// The failures, in WAL mode and in the rollback journal's, by the error and its causes.
    failures: [BTreeMap<String, usize>; 2],
    /// Renders spent first more than once, or spent first with no row in the renders' table, in either mode.
    double_spends: usize,
}

impl Found {
    fn failed(&mut self, journal: SqliteJournalMode, error: &bails::Error) {
        *self.failures[mode(journal)].entry(causes(error)).or_default() += 1;
    }

    fn failures(&self, journal: SqliteJournalMode) -> usize {
        self.failures[mode(journal)].values().sum()
    }
}

/// The index of `journal` in [`Found`]'s counts: 0 for WAL, 1 for the rollback journal.
fn mode(journal: SqliteJournalMode) -> usize {
    usize::from(!matches!(journal, SqliteJournalMode::Wal))
}

/// One round of the stress test, on a database of its own in the journal mode `journal`: saves of many sessions,
/// spends at once of each render of 8 pages, keeps, loads and sessions' saves, all at once, on a pool of 16
/// connections whose busy timeout is `busy`.
async fn stress_round(journal: SqliteJournalMode, busy: Duration, found: &mut Found) {
    const PAGES: u64 = 8;
    const SPENDS: usize = 4;
    found.rounds[mode(journal)] += 1;
    let database = Database::busy(journal, 16, busy).await;
    let store = database.store().await;
    let session = SessionId::generate();
    for page in 1..=PAGES {
        // Alone, the database is never busy.
        store
            .save(&key(&session, page, 0), Bytes::from_static(b"zero"), HOUR)
            .await
            .unwrap();
    }

    let mut spends = tokio::task::JoinSet::new();
    let mut others = tokio::task::JoinSet::new();
    for page in 1..=PAGES {
        for _ in 0..SPENDS {
            let (spender, spent) = (store.clone(), render(&session, page, 1));
            spends.spawn(async move { (page, spender.spend(&spent, HOUR).await) });
        }
        let (keeper, kept) = (store.clone(), render(&session, page, 2));
        others.spawn(async move {
            keeper
                .keep(&kept, &StateToken::new(format!("{page}.0")), HOUR)
                .await
                .map(drop)
        });
        let (loader, owner) = (store.clone(), session.clone());
        others.spawn(async move {
            loader
                .load(&owner, &StateToken::new(format!("{page}.0")))
                .await
                .map(drop)
        });
    }
    for n in 0..32u8 {
        let store = store.clone();
        others.spawn(async move {
            let session = SessionId::generate();
            store
                .save(&key(&session, 1, 1), Bytes::from(vec![n; 4096]), HOUR)
                .await
                .map(drop)
        });
    }
    for n in 0..8u8 {
        let sessions = store.sessions();
        others.spawn(async move {
            sessions
                .save(&SessionId::generate(), Bytes::from(vec![n; 256]), HOUR)
                .await
                .map(drop)
        });
    }

    let mut firsts: BTreeMap<u64, Vec<u32>> = BTreeMap::new();
    while let Some(spent) = spends.join_next().await {
        let (page, spent) = spent.expect("the spend ran");
        found.operations[mode(journal)] += 1;
        match spent {
            Ok(Spend::First { version }) => firsts.entry(page).or_default().push(version),
            Ok(Spend::Spent { .. }) => {}
            Ok(Spend::Clashed) => panic!("renders of distinct ids clashed"),
            Err(error) => found.failed(journal, &error),
        }
    }
    while let Some(done) = others.join_next().await {
        found.operations[mode(journal)] += 1;
        if let Err(error) = done.expect("the task ran") {
            found.failed(journal, &error);
        }
    }
    for (page, versions) in firsts {
        let rows: i64 =
            bails_sqlx::sqlx::query_scalar("SELECT COUNT(*) FROM bails_render WHERE session_id = ? AND instance = ?")
                .bind(session.as_str())
                .bind(i64::try_from(page).unwrap())
                .fetch_one(&database.pool)
                .await
                .unwrap();
        if versions.len() > 1 || rows != 1 {
            found.double_spends += 1;
        }
    }
}

/// Saves, spends, keeps, loads and sessions' saves at once hold when SQLite is busy (#254), and a render is spent
/// first once, with its row (#362): round after round, each on a new database, for `BAILS_STRESS_SECS` seconds, 20 by
/// default.
///
/// - In WAL mode, on pools whose busy timeout is `BAILS_STRESS_BUSY_MS`, 500 ms by default, which the writes of a
///   round outlast, now and then, without the store's tries: none fails.
/// - In the rollback journal's mode, whose commits wait for the readers to let go, on pools whose busy timeout is
///   10 ms: many commits fail, and many operations with them, as writers starve there under so many readers at once,
///   which is why the store's documentation says WAL for a load; none spends a render first twice, or first without
///   its row.
#[tokio::test]
#[ignore = "a stress test of some seconds: cargo test -p bails-sqlx --features sqlite --test sqlite -- --ignored"]
async fn writes_at_once_hold_when_sqlite_is_busy() {
    let seconds = std::env::var("BAILS_STRESS_SECS")
        .ok()
        .and_then(|seconds| seconds.parse().ok())
        .unwrap_or(20);
    let busy = Duration::from_millis(
        std::env::var("BAILS_STRESS_BUSY_MS")
            .ok()
            .and_then(|busy| busy.parse().ok())
            .unwrap_or(500),
    );
    let end = Instant::now() + Duration::from_secs(seconds);
    let mut found = Found::default();
    let mut rounds = 0;
    while Instant::now() < end {
        if rounds % 2 == 0 {
            stress_round(SqliteJournalMode::Wal, busy, &mut found).await;
        } else {
            stress_round(SqliteJournalMode::Delete, Duration::from_millis(10), &mut found).await;
        }
        rounds += 1;
    }
    for journal in [SqliteJournalMode::Wal, SqliteJournalMode::Delete] {
        eprintln!(
            "{journal:?}: {} rounds, {} operations, {} failed: {:#?}",
            found.rounds[mode(journal)],
            found.operations[mode(journal)],
            found.failures(journal),
            found.failures[mode(journal)]
        );
    }
    eprintln!(
        "renders spent first twice or without their row: {}",
        found.double_spends
    );
    assert_eq!(
        (found.failures(SqliteJournalMode::Wal), found.double_spends),
        (0, 0),
        "writes at once failed in WAL mode, or spent a render twice: {:#?}",
        found.failures[0]
    );
}
