//! Keeps Bails' page states, and the users' sessions, in a SQL database (#15): SQLite, PostgreSQL, or MySQL and
//! MariaDB, each behind a Cargo feature of its name (`sqlite`, `postgres`, `mysql`).
//!
//! [`DatabaseStore`] is one [`StateStore`] for all of them: the keys, the versions, the expiry and the limits are
//! written once, on top of `sqlx`, and each database differs only in a small [`Dialect`]: the tables, the upserts and
//! the cleanup statements. Another database is a matter of writing its dialect. Its
//! [`sessions`](DatabaseStore::sessions) are a [`SessionStore`], so the users' sessions can live in the same database.
//!
//! - With SQLite and a file, the store is embedded, as H2 is in the Java world: no server, and the states survive a
//!   restart. Under load, it is best in WAL mode: see [SQLite under load](#sqlite-under-load).
//! - With PostgreSQL or MySQL it is shared: several servers behind one load balancer find the same states.
//!
//! On SQLite and PostgreSQL it also holds an application's own records, those of one table that a screen lists,
//! searches, creates, edits and deletes, such as the CRUD panel of a widgets crate (#155): see the module `records`.
//!
//! ```
//! # #[cfg(feature = "sqlite")]
//! # async fn example() -> bails::Result<()> {
//! use std::time::Duration;
//!
//! use bails::App;
//! use bails_sqlx::SqliteStore;
//! use bails_sqlx::sqlx::sqlite::{SqliteConnectOptions, SqlitePool};
//!
//! let options = SqliteConnectOptions::new().filename("states.db").create_if_missing(true);
//! let pool = SqlitePool::connect_with(options).await.expect("the database opens");
//! let store = SqliteStore::new(pool);
//! store.create_table().await?;
//! store.spawn_cleanup(Duration::from_secs(60));
//!
//! let app = App::builder().session_store(store.sessions()).store(store).build();
//! # let _ = app;
//! # Ok(())
//! # }
//! ```
//!
//! The store uses the application's own connection pool ([`DatabaseStore::new`]), or opens one
//! ([`DatabaseStore::connect`]). `sqlx` comes re-exported, so the pool is of the same version.
//!
//! # Encrypted connections
//!
//! **By default the connection to PostgreSQL, MySQL or MariaDB is not encrypted** (#1671): the password's exchange, the
//! sessions and the pages' states cross the network as they are. TLS takes two things:
//!
//! - the feature `tls` of this crate, or another of `sqlx`'s own TLS features. Without one, a URL that requires TLS
//!   does not connect, and any other connects in the clear;
//! - a mode in the URL that requires it. The default, `prefer` on PostgreSQL and `PREFERRED` on MySQL, goes on
//!   **in the clear, without an error**, when the server offers no TLS, or when someone on the network says so for it.
//!
//! | Mode on PostgreSQL | On MySQL and MariaDB | Encrypted | The server is checked |
//! |---|---|---|---|
//! | `sslmode=disable`, `allow` | `ssl-mode=DISABLED` | never | no |
//! | `sslmode=prefer`, the default | `ssl-mode=PREFERRED`, the default | if the server offers it | no |
//! | `sslmode=require` | `ssl-mode=REQUIRED` | always | no |
//! | `sslmode=verify-ca` | `ssl-mode=VERIFY_CA` | always | its certificate |
//! | `sslmode=verify-full` | `ssl-mode=VERIFY_IDENTITY` | always | its certificate and its name |
//!
//! Over a network, use the last: the ones above it let whoever can answer in the server's place read everything.
//!
//! ```toml
//! bails-sqlx = { version = "0.1", features = ["postgres", "tls"] }
//! ```
//!
//! ```text
//! postgres://user:password@db.example.com/shop?sslmode=verify-full
//! postgres://user:password@db.example.com/shop?sslmode=verify-full&sslrootcert=/etc/ssl/db-ca.pem
//! mysql://user:password@db.example.com/shop?ssl-mode=VERIFY_IDENTITY&ssl-ca=/etc/ssl/db-ca.pem
//! ```
//!
//! The certificate is checked against those the system trusts, and that of `sslrootcert` or `ssl-ca` when the server's
//! is signed by an authority of your own.
//!
//! A store or a backing logs a warning when its pool may go on in the clear to another machine because no mode was
//! chosen. Where the network is trusted, `sslmode=disable` or `ssl-mode=DISABLED` says so, and there is no warning.
//!
//! # Statements of your own
//!
//! `sqlx` comes re-exported, for the statements a page runs itself: the feature `derive` turns on its derives, as
//! `#[derive(FromRow)]`, and [`SqlResultExt::or_failed`] gives a statement's error as Bails' own. The code a derive
//! writes names the crate `sqlx`, so the application has it among its dependencies too, without any feature; Cargo
//! takes the one version for both:
//!
//! ```toml
//! bails-sqlx = { version = "0.2", features = ["derive", "sqlite"] }
//! sqlx = { version = "0.9", default-features = false }
//! ```
//!
//! ```
//! use bails_sqlx::sqlx::FromRow;
//!
//! #[derive(FromRow)]
//! struct Note {
//!     id: i64,
//!     #[sqlx(default)]
//!     text: Option<String>,
//! }
//! ```
//!
//! # The tables
//!
//! The states are kept in one table, `bails_state` unless the application names another ([`DatabaseStore::table`]):
//! the session, the page instance and the version as its primary key, the state's bytes, and when it expires, in
//! milliseconds since the Unix epoch, with an index on it. `saved_at`, in microseconds, orders the saves, for the
//! limits. The sessions are kept in another, `bails_session` unless the application names another
//! ([`DatabaseStore::session_table`]): the session's id, its bytes and when it expires. The renders the pages' events
//! spent (#176) are kept in a third, `bails_render` unless the application names another
//! ([`DatabaseStore::render_table`]): the session, the page instance and the render's id as its primary key, the
//! number of the version the render's event makes, unique within the instance, when the row expires, the number of
//! the version the render's event kept, when it left it as it was (#218), else `NULL`, and the number of the version
//! the render is of (#390). The marks of
//! the renders spent by the pages of a store that keeps their states in the page (#198) are kept in a fourth,
//! `bails_spent` unless the application names another ([`DatabaseStore::spent_table`]): the mark as its primary key,
//! the note of what the render's first event made, and when the row expires. The application creates them with
//! [`create_table`](DatabaseStore::create_table), or leaves them to its own migrations, with the statements
//! [`create_table_statements`](DatabaseStore::create_table_statements) gives:
//!
//! On PostgreSQL:
//!
//! ```sql
//! CREATE TABLE IF NOT EXISTS bails_state (session_id VARCHAR(64) NOT NULL, instance BIGINT NOT NULL,
//!     version BIGINT NOT NULL, state BYTEA NOT NULL, expires_at BIGINT NOT NULL, saved_at BIGINT NOT NULL,
//!     PRIMARY KEY (session_id, instance, version));
//! CREATE INDEX IF NOT EXISTS bails_state_expires_at ON bails_state (expires_at);
//! CREATE TABLE IF NOT EXISTS bails_session (session_id VARCHAR(64) NOT NULL PRIMARY KEY, data BYTEA NOT NULL,
//!     expires_at BIGINT NOT NULL);
//! CREATE INDEX IF NOT EXISTS bails_session_expires_at ON bails_session (expires_at);
//! CREATE TABLE IF NOT EXISTS bails_render (session_id VARCHAR(64) NOT NULL, instance BIGINT NOT NULL,
//!     render_id BIGINT NOT NULL, version BIGINT NOT NULL, expires_at BIGINT NOT NULL, kept BIGINT, rendered BIGINT,
//!     PRIMARY KEY (session_id, instance, render_id), UNIQUE (session_id, instance, version));
//! CREATE INDEX IF NOT EXISTS bails_render_expires_at ON bails_render (expires_at);
//! CREATE TABLE IF NOT EXISTS bails_spent (spent_id VARCHAR(32) NOT NULL PRIMARY KEY, note BYTEA,
//!     expires_at BIGINT NOT NULL);
//! CREATE INDEX IF NOT EXISTS bails_spent_expires_at ON bails_spent (expires_at);
//! ```
//!
//! On SQLite:
//!
//! ```sql
//! CREATE TABLE IF NOT EXISTS bails_state (session_id VARCHAR(64) NOT NULL, instance BIGINT NOT NULL,
//!     version BIGINT NOT NULL, state BLOB NOT NULL, expires_at BIGINT NOT NULL, saved_at BIGINT NOT NULL,
//!     PRIMARY KEY (session_id, instance, version));
//! CREATE INDEX IF NOT EXISTS bails_state_expires_at ON bails_state (expires_at);
//! CREATE TABLE IF NOT EXISTS bails_session (session_id VARCHAR(64) NOT NULL PRIMARY KEY, data BLOB NOT NULL,
//!     expires_at BIGINT NOT NULL);
//! CREATE INDEX IF NOT EXISTS bails_session_expires_at ON bails_session (expires_at);
//! CREATE TABLE IF NOT EXISTS bails_render (session_id VARCHAR(64) NOT NULL, instance BIGINT NOT NULL,
//!     render_id BIGINT NOT NULL, version BIGINT NOT NULL, expires_at BIGINT NOT NULL, kept BIGINT, rendered BIGINT,
//!     PRIMARY KEY (session_id, instance, render_id), UNIQUE (session_id, instance, version));
//! CREATE INDEX IF NOT EXISTS bails_render_expires_at ON bails_render (expires_at);
//! CREATE TABLE IF NOT EXISTS bails_spent (spent_id VARCHAR(32) NOT NULL PRIMARY KEY, note BLOB,
//!     expires_at BIGINT NOT NULL);
//! CREATE INDEX IF NOT EXISTS bails_spent_expires_at ON bails_spent (expires_at);
//! ```
//!
//! On MySQL and MariaDB:
//!
//! ```sql
//! CREATE TABLE IF NOT EXISTS bails_state (session_id VARCHAR(64) NOT NULL, instance BIGINT NOT NULL,
//!     version BIGINT NOT NULL, state LONGBLOB NOT NULL, expires_at BIGINT NOT NULL, saved_at BIGINT NOT NULL,
//!     PRIMARY KEY (session_id, instance, version), INDEX bails_state_expires_at (expires_at));
//! CREATE TABLE IF NOT EXISTS bails_session (session_id VARCHAR(64) NOT NULL PRIMARY KEY, data LONGBLOB NOT NULL,
//!     expires_at BIGINT NOT NULL, INDEX bails_session_expires_at (expires_at));
//! CREATE TABLE IF NOT EXISTS bails_render (session_id VARCHAR(64) NOT NULL, instance BIGINT NOT NULL,
//!     render_id BIGINT NOT NULL, version BIGINT NOT NULL, expires_at BIGINT NOT NULL, kept BIGINT, rendered BIGINT,
//!     PRIMARY KEY (session_id, instance, render_id), UNIQUE (session_id, instance, version),
//!     INDEX bails_render_expires_at (expires_at));
//! CREATE TABLE IF NOT EXISTS bails_spent (spent_id VARCHAR(32) NOT NULL PRIMARY KEY, note BLOB,
//!     expires_at BIGINT NOT NULL, INDEX bails_spent_expires_at (expires_at));
//! ```
//!
//! # Spending renders
//!
//! An event's render is spent (#176) with one statement: it inserts the render's row with the version number after the
//! highest of the instance's, in the states' and the renders' tables, and leaves the row of a render spent before, or
//! of a number another render took at that moment, as it is, without an error. After such a clash the next try takes
//! a number a little further, at random, so that renders spent at the same moment do not clash again: the numbers of
//! a page's versions may skip, which changes nothing. PostgreSQL and SQLite give the inserted
//! row's version with `RETURNING`; no row inserted, the store reads the render's: found, the render was spent; not
//! found, another render took the number, and it tries again, up to 8 times. MySQL and MariaDB have no `RETURNING`,
//! and an `INSERT … SELECT` there locks the rows it reads, which deadlocks spends of one page at the same moment: the
//! store reads the render's version and the next number first, without locks, then inserts the row with that number;
//! a row there already, it reads again. Should the database end a statement for a deadlock all the same, the store
//! tries again too, after a few milliseconds. A spent render is kept as long as a version, and the cleanup deletes it
//! with the states; the store forgets none for their number, so the application's rule on a render's age (#218) is
//! the only one it needs.
//!
//! A row of another version sends a render to the next [slot](RenderKey::slot) of its id (#390); one without
//! `rendered`, from an older Bails, is taken as the render's.
//!
//! A version an event left as it was is kept (#218) with two statements: an `UPDATE` of the version's row, which
//! renews its expiry and makes it the newest of its page and of its session, as a save would, and finds whether it is
//! there; then, when it is, an `UPDATE` of the render's row, which notes the version in `kept`. A spend that finds the
//! render reads `kept`, when it is set, in place of the number the render took, which no other render takes, so the
//! numbers stay unique within the instance. Should the second fail, the version is kept and the render names the
//! number it took, whose version the application then saves as failed, and the render's next event runs, as after any
//! failed event.
//!
//! # Spent renders of a store in the page
//!
//! A store that keeps the states in the page, such as a [`SealedStore`](bails::SealedStore), spends no renders: the
//! application does, in each server's memory, unless the servers share a [`SpentSet`] (#198), which
//! [`spent_set`](DatabaseStore::spent_set) keeps in the marks' table:
//!
//! ```
//! # #[cfg(feature = "postgres")]
//! # async fn example(keys: Vec<bails::SealingKey>, secret: [u8; 32]) -> bails::Result<()> {
//! use bails::{App, SealedStore};
//! use bails_sqlx::PostgresStore;
//!
//! let database = PostgresStore::connect("postgres://bails@db/bails").await?;
//! database.create_table().await?;
//! database.spawn_cleanup(std::time::Duration::from_secs(60));
//! let app = App::builder()
//!     .secret(secret)
//!     .store(SealedStore::encrypted(keys))
//!     .spent_set(database.spent_set())
//!     .build();
//! # let _ = app;
//! # Ok(())
//! # }
//! ```
//!
//! A render's mark is inserted with one statement, which leaves a mark there already as it is, but for its expiry,
//! which it moves by a millisecond on MySQL and MariaDB: PostgreSQL and SQLite insert it with `ON CONFLICT DO
//! NOTHING`, and MySQL and MariaDB with `ON DUPLICATE KEY UPDATE`, whose rows changed tell an insert (1) from a mark
//! there (2), without hiding other errors as `INSERT IGNORE` would. What the render's first event made is noted with an
//! `UPDATE` of the mark's row, and read with a `SELECT` by the mark. The marks and the notes are the application's own,
//! sealed with its secret: the table holds no session, no page and no state. A mark is kept as long as a version,
//! and the cleanup deletes it with the states; one past its time and not yet deleted still counts as spent, which
//! changes nothing, as the state token every event of its render brings expired before it.
//!
//! # Limits and expiry
//!
//! Each save keeps the last versions of its page and the last pages of its session ([`DatabaseStoreLimits`]), by
//! when they were saved: a reload or the back button reads a version without saving, so it does not keep the page
//! longer, as it does in a [`MemoryStore`](bails::state::MemoryStore). Saves at once of the same session may exceed
//! the limits for a moment; the next save trims them.
//!
//! A state or a session past its time to live is not found, and stays in its table until the cleanup deletes it:
//! [`clean_up`](DatabaseStore::clean_up) deletes the expired rows of the three tables in batches, and
//! [`spawn_cleanup`](DatabaseStore::spawn_cleanup) runs it every so often on Tokio. With several servers, only one
//! cleans up at a time: it takes a lease, a row of the states' table of its own, for five minutes at most, and gives it back
//! when it is done. The times are the servers' clocks, so they are kept in step, as with NTP.
//!
//! # SQLite under load
//!
//! SQLite lets one connection write at a time. A statement that finds another writing waits for it, within SQLite,
//! for the pool's busy timeout, 5 seconds by default in `sqlx`, then SQLite refuses it as busy (`SQLITE_BUSY`,
//! «database is locked»). Under load, as when each commit waits for a disk that other programs keep busy, a statement
//! may wait longer than that: the store then runs it again, 4 times in all, after a pause of 10 to 50 milliseconds
//! times the tries so far (#254). It is safe, a spend's included: the store runs each statement on its own, outside a
//! transaction, and a statement SQLite refuses as busy changed nothing, as it either never took the lock to write, or
//! could not commit, and SQLite rolled it back as a whole. The store reads every statement to its end, so it sees the
//! error of a commit that failed, and never takes the rows of a statement rolled back (#362). No other error runs a
//! statement again.
//!
//! A pool of SQLite for the store is best opened in WAL mode, where readers never wait for the writer, nor the writer
//! for them, with `synchronous = NORMAL`, which in WAL mode writes a commit to the disk at the next checkpoint and not
//! at once: a commit then takes the lock for a moment, and a crash of the application loses nothing, though a crash
//! of the machine may lose the last commits. The busy timeout fits the load: a statement may wait about four times
//! it, before it fails.
//!
//! ```
//! # #[cfg(feature = "sqlite")]
//! # async fn example() -> bails::Result<()> {
//! use std::time::Duration;
//!
//! use bails_sqlx::SqliteStore;
//! use bails_sqlx::sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqliteSynchronous};
//!
//! let options = SqliteConnectOptions::new()
//!     .filename("states.db")
//!     .create_if_missing(true)
//!     .journal_mode(SqliteJournalMode::Wal)
//!     .synchronous(SqliteSynchronous::Normal)
//!     .busy_timeout(Duration::from_secs(5));
//! let pool = SqlitePool::connect_with(options).await.expect("the database opens");
//! let store = SqliteStore::new(pool);
//! # let _ = store;
//! # Ok(())
//! # }
//! ```
//!
//! # Sessions that ended on their own
//!
//! The sessions tell the application which of them expired ([`SessionStore::take_expired`], #181), each once, to one
//! of the servers: a session is taken by deleting its row, and the server whose statement deleted it is the one that
//! tells. PostgreSQL and SQLite delete a batch of expired rows and give their ids with `RETURNING`; MySQL and MariaDB,
//! which have no `RETURNING` there, select a batch and delete each row by its id and its expiry. The store finds them
//! in three ways:
//!
//! - `take_expired` deletes the rows whose time ran out.
//! - The cleanup deletes them the same way, and keeps their ids for `take_expired` on the server that ran it, the
//!   newest 10,000: those past that, should nothing take them, are not told.
//! - A save of a session whose row expired, as when a browser brings back the cookie of a session that ended, does not
//!   write over the row: the store takes it first, as `take_expired` would, then saves the new session. PostgreSQL
//!   and SQLite tell that from an upsert that changes nothing when the row expired. MySQL and MariaDB cannot, as the
//!   rows an upsert changed there do not tell an update from a row left as it was, so each save first deletes the
//!   session's row if it expired: one statement more per save, and a save may write over a row that expired in the
//!   moment between the two.

mod backing;
#[cfg(any(feature = "sqlite", feature = "postgres", feature = "mysql"))]
mod counted;
mod dialect;
mod failed;
#[cfg(feature = "sqlite")]
mod odd_values;
#[cfg(any(feature = "sqlite", feature = "postgres", feature = "mysql"))]
pub mod records;
mod sql;
#[cfg(feature = "mysql")]
mod time_span;
mod tls;
pub mod views;
#[cfg(feature = "mysql")]
mod zero_dates;

use std::collections::VecDeque;
use std::fmt;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bails::session::{Forgotten, IsSession, Replaced, SessionStore};
use bails::state::{
    InstanceId, RENDER_SLOTS, RenderKey, SessionId, Spend, SpentId, SpentSet, StateKey, StateStore, StateToken,
    StoredState,
};
use bails::{BoxFuture, Error, ErrorKind};
use bytes::Bytes;
use sqlx::Pool;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

#[cfg(feature = "mysql")]
pub use backing::MySqlBacking;
#[cfg(feature = "postgres")]
pub use backing::PostgresBacking;
#[cfg(feature = "sqlite")]
pub use backing::SqliteBacking;
pub use backing::{DEFAULT_BACKING_TABLE, DatabaseBacking};
#[cfg(all(feature = "sqlite", feature = "chrono"))]
pub use counted::{Count, Dated};
#[cfg(any(feature = "sqlite", feature = "postgres", feature = "mysql"))]
pub use counted::{Counted, NotCounted};
#[cfg(feature = "mysql")]
pub use dialect::MySql;
#[cfg(feature = "postgres")]
pub use dialect::Postgres;
#[cfg(feature = "sqlite")]
pub use dialect::Sqlite;
pub use dialect::{Dialect, SessionSaving, SessionTaking, Spending, SpentStatements};
pub use failed::SqlResultExt;
#[cfg(feature = "sqlite")]
pub use odd_values::{Held, OddValues, Stored};
pub use sql::Sql;
pub use sqlx;
#[cfg(feature = "mysql")]
pub use time_span::{NotATimeSpan, TimeSpan};
#[cfg(feature = "mysql")]
pub use zero_dates::ZeroDates;

use dialect::COLUMNS;
use sql::Value;
// Only the tests in Docker use it, but a dev-dependency cannot be optional.
#[cfg(feature = "containers")]
use testcontainers_modules as _;

/// The states' table's name, unless the application names another.
pub const DEFAULT_TABLE: &str = "bails_state";

/// The sessions' table's name, unless the application names another.
pub const DEFAULT_SESSION_TABLE: &str = "bails_session";

/// The renders' table's name (#176), unless the application names another.
pub const DEFAULT_RENDER_TABLE: &str = "bails_render";

/// The table's name of the marks of the renders a [`SpentSet`] spent (#198), unless the application names another.
pub const DEFAULT_SPENT_TABLE: &str = "bails_spent";

/// How many times a spend tries again when another render took its version number at the same time (#176).
const SPEND_TRIES: usize = 8;

/// How many times a session's save tries again when it finds its row expired (#181).
const SAVE_TRIES: usize = 8;

/// A [`DatabaseStore`] on PostgreSQL.
#[cfg(feature = "postgres")]
pub type PostgresStore = DatabaseStore<Postgres>;

/// A [`DatabaseStore`] on SQLite.
#[cfg(feature = "sqlite")]
pub type SqliteStore = DatabaseStore<Sqlite>;

/// A [`DatabaseStore`] on MySQL or MariaDB.
#[cfg(feature = "mysql")]
pub type MySqlStore = DatabaseStore<MySql>;

/// The session of the cleanup's lease, which no session id that Bails makes can be.
const LEASE_SESSION: &str = "bails:cleanup";

/// How long the cleanup's lease lasts at most, should its server stop before giving it back.
const LEASE: Duration = Duration::from_secs(300);

/// The longest session id the table holds.
const SESSION_ID_LEN: usize = 64;

/// How many ids of sessions it took as expired a store keeps until the sessions' `take_expired` takes them (#181).
const FORGOTTEN_KEPT: usize = 10_000;

/// How many ids of sessions are read at once, as one is looked for by its key.
const LISTED: i64 = 1000;

/// How much a [`DatabaseStore`] keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatabaseStoreLimits {
    /// Page instances of one session; those saved longest ago go first.
    pub pages_per_session: usize,
    /// Versions of one page instance; those saved longest ago go first.
    pub versions_per_page: usize,
}

impl Default for DatabaseStoreLimits {
    /// 20 pages per session, 10 versions each, as a [`MemoryStore`](bails::state::MemoryStore) keeps.
    fn default() -> Self {
        Self {
            pages_per_session: 20,
            versions_per_page: 10,
        }
    }
}

/// Keeps the states in a table of a SQL database, through a `sqlx` pool; see [the crate](crate). Its tokens are
/// `<instance>.<version>`, looked up within the session that asks.
///
/// It is cheap to clone: the clones share the pool.
pub struct DatabaseStore<D: Dialect> {
    pool: Pool<D::Database>,
    table: Arc<str>,
    session_table: Arc<str>,
    render_table: Arc<str>,
    spent_table: Arc<str>,
    statements: Arc<Statements>,
    limits: DatabaseStoreLimits,
    batch: u32,
    clock: Arc<AtomicI64>,
    forgotten: Arc<Mutex<VecDeque<SessionId>>>,
    dialect: PhantomData<fn() -> D>,
}

impl<D: Dialect> Clone for DatabaseStore<D> {
    fn clone(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            table: self.table.clone(),
            session_table: self.session_table.clone(),
            render_table: self.render_table.clone(),
            spent_table: self.spent_table.clone(),
            statements: self.statements.clone(),
            limits: self.limits,
            batch: self.batch,
            clock: self.clock.clone(),
            forgotten: self.forgotten.clone(),
            dialect: PhantomData,
        }
    }
}

impl<D: Dialect> fmt::Debug for DatabaseStore<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DatabaseStore")
            .field("database", &<D::Database as sqlx::Database>::NAME)
            .field("table", &self.table)
            .field("session_table", &self.session_table)
            .field("render_table", &self.render_table)
            .field("spent_table", &self.spent_table)
            .field("limits", &self.limits)
            .field("batch", &self.batch)
            .finish_non_exhaustive()
    }
}

impl<D: Dialect> DatabaseStore<D> {
    /// A store on the application's pool, in the tables `bails_state`, `bails_session`, `bails_render` and
    /// `bails_spent`, with the [default limits](DatabaseStoreLimits::default).
    pub fn new(pool: Pool<D::Database>) -> Self {
        tls::warn_if_undecided::<D>(&pool);
        Self {
            pool,
            table: Arc::from(DEFAULT_TABLE),
            session_table: Arc::from(DEFAULT_SESSION_TABLE),
            render_table: Arc::from(DEFAULT_RENDER_TABLE),
            spent_table: Arc::from(DEFAULT_SPENT_TABLE),
            statements: Arc::new(Statements::new::<D>(
                DEFAULT_TABLE,
                DEFAULT_SESSION_TABLE,
                DEFAULT_RENDER_TABLE,
                DEFAULT_SPENT_TABLE,
            )),
            limits: DatabaseStoreLimits::default(),
            batch: 1000,
            clock: Arc::default(),
            forgotten: Arc::default(),
            dialect: PhantomData,
        }
    }

    /// A store on a pool of its own, opened with `sqlx`'s defaults for `url`, such as
    /// `postgres://user:password@host/database?sslmode=verify-full`. Without a mode that requires TLS the connection
    /// may not be encrypted: see [the crate](crate#encrypted-connections).
    pub async fn connect(url: &str) -> bails::Result<Self> {
        let pool = Pool::connect(url)
            .await
            .map_err(|error| Error::internal("the database store cannot connect to its database", error))?;
        Ok(Self::new(pool))
    }

    /// Keeps the states in the table `name`.
    ///
    /// # Panics
    ///
    /// When `name` is not letters, digits and underscores, starting with a letter or an underscore: it goes into the
    /// statements as it is.
    pub fn table(mut self, name: &str) -> Self {
        self.table = Arc::from(checked(name));
        self.statements = self.statements();
        self
    }

    /// Keeps the sessions in the table `name`.
    ///
    /// # Panics
    ///
    /// As [`table`](Self::table), when `name` is not letters, digits and underscores.
    pub fn session_table(mut self, name: &str) -> Self {
        self.session_table = Arc::from(checked(name));
        self.statements = self.statements();
        self
    }

    /// Keeps the spent renders (#176) in the table `name`.
    ///
    /// # Panics
    ///
    /// As [`table`](Self::table), when `name` is not letters, digits and underscores.
    pub fn render_table(mut self, name: &str) -> Self {
        self.render_table = Arc::from(checked(name));
        self.statements = self.statements();
        self
    }

    /// Keeps the marks of the renders its [`spent_set`](Self::spent_set) spends (#198) in the table `name`.
    ///
    /// # Panics
    ///
    /// As [`table`](Self::table), when `name` is not letters, digits and underscores.
    pub fn spent_table(mut self, name: &str) -> Self {
        self.spent_table = Arc::from(checked(name));
        self.statements = self.statements();
        self
    }

    fn statements(&self) -> Arc<Statements> {
        Arc::new(Statements::new::<D>(
            &self.table,
            &self.session_table,
            &self.render_table,
            &self.spent_table,
        ))
    }

    /// Keeps as much as `limits` says; each is at least 1.
    pub fn limits(mut self, limits: DatabaseStoreLimits) -> Self {
        self.limits = DatabaseStoreLimits {
            pages_per_session: limits.pages_per_session.max(1),
            versions_per_page: limits.versions_per_page.max(1),
        };
        self
    }

    /// The cleanup deletes at most `rows` rows per statement, at least 1; 1000 by default.
    pub fn cleanup_batch(mut self, rows: u32) -> Self {
        self.batch = rows.max(1);
        self
    }

    /// The pool it uses.
    pub fn pool(&self) -> &Pool<D::Database> {
        &self.pool
    }

    /// The statements that create the tables of the states, of the sessions, of the renders and of the spent renders'
    /// marks and their indexes, unless they are there, for the application's own migrations;
    /// [`create_table`](Self::create_table) runs them.
    pub fn create_table_statements(&self) -> &[String] {
        &self.statements.create
    }

    /// Creates the tables of the states, of the sessions, of the renders and of the spent renders' marks and their
    /// indexes, unless they are there.
    pub async fn create_table(&self) -> bails::Result<()> {
        for statement in &self.statements.create {
            D::Database::execute(&self.pool, statement, Vec::new())
                .await
                .map_err(|error| Error::internal("the database store cannot create its table", error))?;
        }
        Ok(())
    }

    /// Deletes the expired states, sessions, spent renders and marks, in batches, unless another server is doing it: the
    /// number of rows deleted, or `None` when another holds the lease. The sessions' ids it keeps for the sessions'
    /// [`take_expired`](SessionStore::take_expired) (#181).
    pub async fn clean_up(&self) -> bails::Result<Option<u64>> {
        let now = now_millis();
        let until = now.saturating_add(millis(LEASE));
        if !self.take_lease(now, until).await? {
            return Ok(None);
        }
        let deleted = async {
            let mut deleted = self.delete_expired(&self.statements.delete_expired, now).await?;
            deleted += self.forget_expired_sessions(now).await?;
            deleted += self
                .delete_expired(&self.statements.delete_expired_renders, now)
                .await?;
            deleted += self.delete_expired(&self.statements.delete_expired_marks, now).await?;
            Ok::<_, Error>(deleted)
        }
        .await;
        // The lease goes back even when deleting failed, so the next round need not wait for it to end.
        let released = D::Database::execute(
            &self.pool,
            &self.statements.release_lease,
            vec![
                Value::Int(now_millis()),
                Value::Text(LEASE_SESSION.to_owned()),
                Value::Int(until),
            ],
        )
        .await;
        let deleted = deleted?;
        released.map_err(|error| Error::internal("the database store cannot give its cleanup lease back", error))?;
        Ok(Some(deleted))
    }

    /// Runs [`clean_up`](Self::clean_up) now and then every `period`, on Tokio, until the task is aborted. A failure
    /// is logged, and the next round tries again.
    pub fn spawn_cleanup(&self, period: Duration) -> JoinHandle<()> {
        let store = self.clone();
        tokio::spawn(async move {
            let mut rounds = tokio::time::interval(period);
            rounds.set_missed_tick_behavior(MissedTickBehavior::Delay);
            loop {
                rounds.tick().await;
                match store.clean_up().await {
                    Ok(Some(deleted)) => {
                        tracing::debug!(table = %store.table, deleted, "deleted the expired page states");
                    }
                    Ok(None) => {
                        tracing::debug!(table = %store.table, "another server is deleting the expired page states");
                    }
                    Err(error) => {
                        tracing::warn!(table = %store.table, %error, "cannot delete the expired page states");
                    }
                }
            }
        })
    }

    async fn take_lease(&self, now: i64, until: i64) -> bails::Result<bool> {
        let failed = |error| Error::internal("the database store cannot take its cleanup lease", error);
        let renewed = D::Database::execute(
            &self.pool,
            &self.statements.renew_lease,
            vec![
                Value::Int(until),
                Value::Int(self.tick()),
                Value::Text(LEASE_SESSION.to_owned()),
                Value::Int(now),
            ],
        )
        .await
        .map_err(failed)?;
        if renewed > 0 {
            return Ok(true);
        }
        let taken = D::Database::execute(
            &self.pool,
            &self.statements.take_lease,
            vec![
                Value::Text(LEASE_SESSION.to_owned()),
                Value::Bytes(Vec::new()),
                Value::Int(until),
                Value::Int(self.tick()),
            ],
        )
        .await;
        match taken {
            Ok(_) => Ok(true),
            Err(sqlx::Error::Database(error)) if error.is_unique_violation() => Ok(false),
            Err(error) => Err(failed(error)),
        }
    }

    async fn delete_expired(&self, statement: &str, now: i64) -> bails::Result<u64> {
        let mut deleted = 0;
        loop {
            let batch = D::Database::execute(
                &self.pool,
                statement,
                vec![Value::Int(now), Value::Int(i64::from(self.batch))],
            )
            .await
            .map_err(|error| Error::internal("the database store cannot delete what expired", error))?;
            deleted += batch;
            if batch < u64::from(self.batch) {
                return Ok(deleted);
            }
        }
    }

    /// Takes the sessions whose time ran out, in batches, and keeps their ids for the sessions'
    /// [`take_expired`](SessionStore::take_expired) (#181): the number of them.
    async fn forget_expired_sessions(&self, now: i64) -> bails::Result<u64> {
        let mut taken = 0;
        loop {
            let batch = self.take_expired_sessions(now, i64::from(self.batch)).await?;
            let rows = batch.len() as u64;
            self.forgot(batch);
            taken += rows;
            if rows < u64::from(self.batch) {
                return Ok(taken);
            }
        }
    }

    /// Deletes up to `limit` of the sessions whose time ran out at `now`, and gives the ids of those this call deleted.
    async fn take_expired_sessions(&self, now: i64, limit: i64) -> bails::Result<Vec<SessionId>> {
        let failed = |error| Error::internal("the database store cannot take the expired sessions", error);
        let ids = match &self.statements.take_expired_sessions {
            SessionTaking::Returning(take) => D::Database::fetch_texts(
                &self.pool,
                take,
                vec![Value::Int(now), Value::Int(limit), Value::Int(now)],
            )
            .await
            .map_err(failed)?,
            SessionTaking::SelectThenDelete(select) => {
                let candidates = D::Database::fetch_texts(&self.pool, select, vec![Value::Int(now), Value::Int(limit)])
                    .await
                    .map_err(failed)?;
                let mut taken = Vec::with_capacity(candidates.len());
                for id in candidates {
                    if self.take_expired_session(&id, now).await.map_err(failed)? {
                        taken.push(id);
                    }
                }
                taken
            }
        };
        Ok(ids.into_iter().map(SessionId::new).collect())
    }

    /// Deletes the session of `id` if its time ran out at `now`: whether this call deleted it.
    async fn take_expired_session(&self, id: &str, now: i64) -> Result<bool, sqlx::Error> {
        let deleted = D::Database::execute(
            &self.pool,
            &self.statements.take_expired_session,
            vec![Value::Text(id.to_owned()), Value::Int(now)],
        )
        .await?;
        Ok(deleted > 0)
    }

    /// Keeps the ids of sessions this store took as expired, the newest [`FORGOTTEN_KEPT`].
    fn forgot(&self, ids: impl IntoIterator<Item = SessionId>) {
        let mut forgotten = self.forgotten.lock().unwrap_or_else(PoisonError::into_inner);
        for id in ids {
            if forgotten.len() >= FORGOTTEN_KEPT {
                forgotten.pop_front();
            }
            forgotten.push_back(id);
        }
    }

    /// A time for `saved_at`: microseconds since the Unix epoch, and always later than the last one this store gave,
    /// so two saves never tie.
    fn tick(&self) -> i64 {
        let now = now_micros();
        let mut last = self.clock.load(Ordering::Relaxed);
        loop {
            let next = now.max(last.saturating_add(1));
            match self
                .clock
                .compare_exchange_weak(last, next, Ordering::Relaxed, Ordering::Relaxed)
            {
                Ok(_) => return next,
                Err(seen) => last = seen,
            }
        }
    }

    async fn save_now(&self, key: &StateKey, state: Bytes, ttl: Duration) -> bails::Result<StateToken> {
        let failed = |error| Error::internal("the database store cannot save a page state", error);
        check_length(&key.session)?;
        let session = key.session.as_str();
        let instance = instance(key.instance);
        let expires = now_millis().saturating_add(millis(ttl));
        D::Database::execute(
            &self.pool,
            &self.statements.upsert,
            vec![
                Value::Text(session.to_owned()),
                Value::Int(instance),
                Value::Int(i64::from(key.version)),
                Value::Bytes(Vec::from(state)),
                Value::Int(expires),
                Value::Int(self.tick()),
            ],
        )
        .await
        .map_err(failed)?;

        // The session's rows, the latest saved first: what goes beyond the limits.
        let saves = D::Database::fetch_pairs(
            &self.pool,
            &self.statements.saves,
            vec![Value::Text(session.to_owned())],
        )
        .await
        .map_err(failed)?;
        let mut versions = saves
            .iter()
            .filter(|(page, _)| *page == instance)
            .map(|(_, saved)| *saved);
        if let Some(cut) = versions.nth(self.limits.versions_per_page) {
            D::Database::execute(
                &self.pool,
                &self.statements.trim_versions,
                vec![Value::Text(session.to_owned()), Value::Int(instance), Value::Int(cut)],
            )
            .await
            .map_err(failed)?;
        }
        let mut pages = Vec::new();
        for (page, _) in &saves {
            if !pages.contains(page) {
                pages.push(*page);
            }
        }
        for page in pages.iter().skip(self.limits.pages_per_session) {
            for statement in [&self.statements.remove_page, &self.statements.remove_page_renders] {
                D::Database::execute(
                    &self.pool,
                    statement,
                    vec![Value::Text(session.to_owned()), Value::Int(*page)],
                )
                .await
                .map_err(failed)?;
            }
        }
        Ok(StateToken::new(format!("{}.{}", key.instance.0, key.version)))
    }

    async fn load_now(&self, session: &SessionId, token: &StateToken) -> bails::Result<Option<StoredState>> {
        let Some((instance, version)) = parse(token) else {
            return Ok(None);
        };
        let state = D::Database::fetch_bytes(
            &self.pool,
            &self.statements.load,
            vec![
                Value::Text(session.as_str().to_owned()),
                Value::Int(self::instance(instance)),
                Value::Int(i64::from(version)),
                Value::Int(now_millis()),
            ],
        )
        .await
        .map_err(|error| Error::internal("the database store cannot load a page state", error))?;
        Ok(state.map(|state| StoredState {
            key: StateKey {
                session: session.clone(),
                instance,
                version,
                tab: None,
            },
            state: Bytes::from(state),
        }))
    }

    /// Spends `render` (#176) in the first slot of its id that no render of another version holds (#390).
    async fn spend_now(&self, render: &RenderKey, ttl: Duration) -> bails::Result<Spend> {
        check_length(&render.session)?;
        for slot in 0..RENDER_SLOTS {
            if let Some(spend) = self.spend_in(render, render.slot(slot), ttl).await? {
                return Ok(spend);
            }
        }
        Ok(Spend::Clashed)
    }

    /// Spends `render` under `id`, one of its slots: its row is inserted with the next version number, or found; `None`
    /// when another version's render holds it. Should another render take that number at the same time, which leaves
    /// neither row, or the database end the statement for a deadlock, it tries again, a few times.
    async fn spend_in(&self, render: &RenderKey, id: u64, ttl: Duration) -> bails::Result<Option<Spend>> {
        for tried in 1..=SPEND_TRIES {
            // The next number, or, after renders clashed, one a little further, at random, so they do not clash again.
            let step = match tried {
                1 => 1,
                _ => 1 + random() % (16 * u64::try_from(tried - 1).unwrap_or(u64::MAX)),
            };
            match self.try_spend(render, id, ttl, i64::try_from(step).unwrap_or(1)).await {
                Ok(Tried::Inserted(version)) => {
                    return Ok(Some(Spend::First {
                        version: version_number(version)?,
                    }));
                }
                Ok(Tried::Found(version)) => {
                    let version = version_number(version)?;
                    return Ok(Some(Spend::Spent {
                        version,
                        token: StateToken::new(format!("{}.{version}", render.instance.0)),
                    }));
                }
                Ok(Tried::Other) => return Ok(None),
                Ok(Tried::Taken) => {}
                Err(error) if deadlock(&error) => tokio::time::sleep(pause(tried)).await,
                Err(error) => return Err(Error::internal("the database store cannot spend a render", error)),
            }
        }
        Err(Error::new(
            ErrorKind::Internal,
            format!(
                "the database store could not spend a render in {SPEND_TRIES} tries: other renders took the numbers"
            ),
        ))
    }

    /// One try of [`spend_in`](Self::spend_in).
    async fn try_spend(&self, render: &RenderKey, id: u64, ttl: Duration, step: i64) -> Result<Tried, sqlx::Error> {
        let session = || Value::Text(render.session.as_str().to_owned());
        let page = Value::Int(instance(render.instance));
        let id = Value::Int(i64::from_ne_bytes(id.to_ne_bytes()));
        let rendered = || Value::Int(i64::from(render.version));
        let expires = Value::Int(now_millis().saturating_add(millis(ttl)));
        let versions = [session(), page.clone(), session(), page.clone(), rendered()];
        let found = |spent: i64| if spent < 0 { Tried::Other } else { Tried::Found(spent) };
        match &self.statements.spend {
            Spending::Returning(spend) => {
                let mut values = vec![
                    session(),
                    page.clone(),
                    id.clone(),
                    Value::Int(step),
                    expires,
                    rendered(),
                ];
                values.extend(versions);
                if let Some(version) = D::Database::fetch_int(&self.pool, spend, values).await? {
                    return Ok(Tried::Inserted(version));
                }
                let read = vec![rendered(), session(), page, id];
                let spent = D::Database::fetch_int(&self.pool, &self.statements.read_render, read).await?;
                Ok(spent.map_or(Tried::Taken, found))
            }
            Spending::ProbeThenInsert { probe, insert } => {
                let mut values = vec![rendered(), session(), page.clone(), id.clone()];
                values.extend(versions);
                let next = match D::Database::fetch_int_pair(&self.pool, probe, values).await? {
                    Some((Some(spent), _)) => return Ok(found(spent)),
                    Some((None, Some(highest))) => highest.saturating_add(step),
                    _ => return Err(sqlx::Error::RowNotFound),
                };
                let values = vec![session(), page, id, Value::Int(next), expires, rendered()];
                Ok(if D::Database::execute(&self.pool, insert, values).await? == 1 {
                    Tried::Inserted(next)
                } else {
                    Tried::Taken
                })
            }
        }
    }

    /// Keeps the version `render` rendered (#218): its row renewed for `ttl` and saved now, for the limits, then the
    /// render's row noted as having kept it; `None` when the version is gone.
    async fn keep_now(&self, render: &RenderKey, ttl: Duration) -> bails::Result<Option<StateToken>> {
        let failed = |error| Error::internal("the database store cannot keep a page state", error);
        check_length(&render.session)?;
        let session = || Value::Text(render.session.as_str().to_owned());
        let page = || Value::Int(instance(render.instance));
        let rendered = || Value::Int(i64::from(render.version));
        let now = now_millis();
        let expires = now.saturating_add(millis(ttl));
        let kept = D::Database::execute(
            &self.pool,
            &self.statements.keep_state,
            vec![
                Value::Int(expires),
                Value::Int(expires),
                Value::Int(self.tick()),
                session(),
                page(),
                rendered(),
                Value::Int(now),
            ],
        )
        .await
        .map_err(failed)?;
        if kept == 0 {
            return Ok(None);
        }
        for slot in 0..RENDER_SLOTS {
            let id = Value::Int(i64::from_ne_bytes(render.slot(slot).to_ne_bytes()));
            let values = vec![rendered(), session(), page(), id, rendered()];
            if D::Database::execute(&self.pool, &self.statements.keep_render, values)
                .await
                .map_err(failed)?
                > 0
            {
                break;
            }
        }
        Ok(Some(StateToken::new(format!(
            "{}.{}",
            render.instance.0, render.version
        ))))
    }
}

/// What one try of a spend found.
enum Tried {
    /// The render's row went in, with this version number.
    Inserted(i64),
    /// The render was spent before, with this one.
    Found(i64),
    /// A render of another version holds the slot (#390).
    Other,
    /// Another render took the number at the same moment.
    Taken,
}

/// Whether the database ended a statement for a deadlock or a serialization failure, which MySQL and MariaDB do when
/// renders of one page are spent at the same moment, and which a statement run again gets past.
fn deadlock(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|error| error.code())
        .is_some_and(|code| code == "40001" || code == "40P01")
}

/// How long a spend waits before trying again after a deadlock: a few milliseconds more each time, and a random part,
/// so the spends that met do not meet again.
fn pause(tried: usize) -> Duration {
    let tried = u64::try_from(tried).unwrap_or(u64::MAX);
    Duration::from_micros(tried.saturating_mul(1_000).saturating_add(random() % 2_000))
}

/// A number from the standard library's random hash keys: enough to spread spends that clash.
pub(crate) fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

impl<D: Dialect> StateStore for DatabaseStore<D> {
    fn instance_of(&self, _session: &SessionId, token: &StateToken) -> Option<InstanceId> {
        parse(token).map(|(instance, _)| instance)
    }

    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, bails::Result<StateToken>> {
        Box::pin(self.save_now(key, state, ttl))
    }

    fn load<'a>(
        &'a self,
        session: &'a SessionId,
        token: &'a StateToken,
    ) -> BoxFuture<'a, bails::Result<Option<StoredState>>> {
        Box::pin(self.load_now(session, token))
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, bails::Result<()>> {
        Box::pin(async move {
            for statement in [&self.statements.remove_session, &self.statements.remove_session_renders] {
                D::Database::execute(&self.pool, statement, vec![Value::Text(session.as_str().to_owned())])
                    .await
                    .map_err(|error| Error::internal("the database store cannot remove a session's states", error))?;
            }
            Ok(())
        })
    }

    fn spends_renders(&self) -> bool {
        true
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, bails::Result<Spend>> {
        Box::pin(self.spend_now(render, ttl))
    }

    fn keep<'a>(
        &'a self,
        render: &'a RenderKey,
        _token: &'a StateToken,
        ttl: Duration,
    ) -> BoxFuture<'a, bails::Result<Option<StateToken>>> {
        Box::pin(self.keep_now(render, ttl))
    }
}

/// The users' sessions, kept in a [`DatabaseStore`]'s database, in its sessions' table, as a [`SessionStore`]; the
/// store's [`sessions`](DatabaseStore::sessions) give it. It shares the store's pool, and the store's cleanup deletes
/// the expired sessions too, which it then tells ([`take_expired`](SessionStore::take_expired)): see
/// [the crate](crate#sessions-that-ended-on-their-own).
pub struct DatabaseSessionStore<D: Dialect> {
    store: DatabaseStore<D>,
}

impl<D: Dialect> Clone for DatabaseSessionStore<D> {
    fn clone(&self) -> Self {
        Self {
            store: self.store.clone(),
        }
    }
}

impl<D: Dialect> fmt::Debug for DatabaseSessionStore<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DatabaseSessionStore")
            .field("database", &<D::Database as sqlx::Database>::NAME)
            .field("table", &self.store.session_table)
            .finish_non_exhaustive()
    }
}

impl<D: Dialect> DatabaseStore<D> {
    /// The users' sessions, in the sessions' table of the same database.
    pub fn sessions(&self) -> DatabaseSessionStore<D> {
        DatabaseSessionStore { store: self.clone() }
    }

    /// The renders spent by the pages of a store that keeps their states in the page (#198), in the marks' table of
    /// the same database, which the servers share: see [the crate](crate#spent-renders-of-a-store-in-the-page).
    pub fn spent_set(&self) -> DatabaseSpentSet<D> {
        DatabaseSpentSet { store: self.clone() }
    }
}

/// The renders spent by the pages of a store that keeps their states in the page, such as a
/// [`SealedStore`](bails::SealedStore), kept in a [`DatabaseStore`]'s database as a [`SpentSet`] (#198), so several
/// servers without sticky sessions run a double submit once: see
/// [the crate](crate#spent-renders-of-a-store-in-the-page). The store's [`spent_set`](DatabaseStore::spent_set) gives
/// it. It shares the store's pool, and the store's cleanup deletes the expired marks too.
pub struct DatabaseSpentSet<D: Dialect> {
    store: DatabaseStore<D>,
}

impl<D: Dialect> Clone for DatabaseSpentSet<D> {
    fn clone(&self) -> Self {
        Self {
            store: self.store.clone(),
        }
    }
}

impl<D: Dialect> fmt::Debug for DatabaseSpentSet<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DatabaseSpentSet")
            .field("database", &<D::Database as sqlx::Database>::NAME)
            .field("table", &self.store.spent_table)
            .finish_non_exhaustive()
    }
}

impl<D: Dialect> SpentSet for DatabaseSpentSet<D> {
    fn spend<'a>(&'a self, id: &'a SpentId, ttl: Duration) -> BoxFuture<'a, bails::Result<bool>> {
        Box::pin(async move {
            let store = &self.store;
            let changed = D::Database::execute(
                &store.pool,
                &store.statements.spend_mark,
                vec![
                    Value::Text(id.as_str().to_owned()),
                    Value::Int(now_millis().saturating_add(millis(ttl))),
                ],
            )
            .await
            .map_err(|error| Error::internal("the database store cannot spend a render's mark", error))?;
            Ok(changed == 1)
        })
    }

    fn note<'a>(&'a self, id: &'a SpentId, note: Bytes, ttl: Duration) -> BoxFuture<'a, bails::Result<()>> {
        Box::pin(async move {
            let store = &self.store;
            D::Database::execute(
                &store.pool,
                &store.statements.note_mark,
                vec![
                    Value::Bytes(note.to_vec()),
                    Value::Int(now_millis().saturating_add(millis(ttl))),
                    Value::Text(id.as_str().to_owned()),
                ],
            )
            .await
            .map_err(|error| Error::internal("the database store cannot note what an event made", error))?;
            Ok(())
        })
    }

    fn noted<'a>(&'a self, id: &'a SpentId) -> BoxFuture<'a, bails::Result<Option<Bytes>>> {
        Box::pin(async move {
            let store = &self.store;
            let note = D::Database::fetch_bytes(
                &store.pool,
                &store.statements.noted_mark,
                vec![Value::Text(id.as_str().to_owned())],
            )
            .await
            .map_err(|error| Error::internal("the database store cannot read what an event made", error))?;
            Ok(note.map(Bytes::from))
        })
    }
}

impl<D: Dialect> SessionStore for DatabaseSessionStore<D> {
    fn save<'a>(
        &'a self,
        id: &'a SessionId,
        session: Bytes,
        ttl: Duration,
    ) -> BoxFuture<'a, bails::Result<Option<String>>> {
        Box::pin(async move {
            check_length(id)?;
            let failed = |error| Error::internal("the database store cannot save a session", error);
            let store = &self.store;
            let now = now_millis();
            let row = || {
                vec![
                    Value::Text(id.as_str().to_owned()),
                    Value::Bytes(session.to_vec()),
                    Value::Int(now.saturating_add(millis(ttl))),
                ]
            };
            match &store.statements.save_session {
                SessionSaving::Conditional(upsert) => {
                    for _ in 0..SAVE_TRIES {
                        let mut values = row();
                        values.push(Value::Int(now));
                        if D::Database::execute(&store.pool, upsert, values)
                            .await
                            .map_err(failed)?
                            > 0
                        {
                            return Ok(None);
                        }
                        // The row of this id expired: it is taken as forgotten, unless another request took it.
                        if store.take_expired_session(id.as_str(), now).await.map_err(failed)? {
                            store.forgot([id.clone()]);
                        }
                    }
                    Err(Error::new(
                        ErrorKind::Internal,
                        "the database store cannot save a session: other saves keep giving it an expired row",
                    ))
                }
                SessionSaving::DeleteFirst(upsert) => {
                    if store.take_expired_session(id.as_str(), now).await.map_err(failed)? {
                        store.forgot([id.clone()]);
                    }
                    D::Database::execute(&store.pool, upsert, row()).await.map_err(failed)?;
                    Ok(None)
                }
            }
        })
    }

    fn replace<'a>(
        &'a self,
        id: &'a SessionId,
        session: Bytes,
        ttl: Duration,
    ) -> BoxFuture<'a, bails::Result<Replaced>> {
        Box::pin(async move {
            let now = now_millis();
            // One statement: a row that another request or server deletes meanwhile is not written again. A row left as
            // it was counts too, on MySQL as well, whose rows `sqlx` counts as found.
            let written = D::Database::execute(
                &self.store.pool,
                &self.store.statements.replace_session,
                vec![
                    Value::Bytes(session.to_vec()),
                    Value::Int(now.saturating_add(millis(ttl))),
                    Value::Text(id.as_str().to_owned()),
                    Value::Int(now),
                ],
            )
            .await
            .map_err(|error| Error::internal("the database store cannot save a session", error))?;
            Ok(match written {
                0 => Replaced::Gone,
                _ => Replaced::Kept(None),
            })
        })
    }

    fn load<'a>(&'a self, id: &'a SessionId, _carried: Option<&'a str>) -> BoxFuture<'a, bails::Result<Option<Bytes>>> {
        Box::pin(async move {
            let session = D::Database::fetch_bytes(
                &self.store.pool,
                &self.store.statements.load_session,
                vec![Value::Text(id.as_str().to_owned()), Value::Int(now_millis())],
            )
            .await
            .map_err(|error| Error::internal("the database store cannot load a session", error))?;
            Ok(session.map(Bytes::from))
        })
    }

    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, bails::Result<()>> {
        Box::pin(async move {
            D::Database::execute(
                &self.store.pool,
                &self.store.statements.remove_session_data,
                vec![Value::Text(id.as_str().to_owned())],
            )
            .await
            .map_err(|error| Error::internal("the database store cannot remove a session", error))?;
            Ok(())
        })
    }

    fn take<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, bails::Result<bool>> {
        Box::pin(async move {
            // A row whose time ran out stays for `take_expired`.
            let deleted = D::Database::execute(
                &self.store.pool,
                &self.store.statements.take_session,
                vec![Value::Text(id.as_str().to_owned()), Value::Int(now_millis())],
            )
            .await
            .map_err(|error| Error::internal("the database store cannot take a session", error))?;
            Ok(deleted > 0)
        })
    }

    fn take_expired<'a>(&'a self, limit: usize) -> BoxFuture<'a, bails::Result<Vec<(SessionId, Forgotten)>>> {
        Box::pin(async move {
            let store = &self.store;
            let mut taken: Vec<SessionId> = {
                let mut forgotten = store.forgotten.lock().unwrap_or_else(PoisonError::into_inner);
                let kept = forgotten.len().min(limit);
                forgotten.drain(..kept).collect()
            };
            if taken.len() < limit {
                let more = i64::try_from(limit - taken.len()).unwrap_or(i64::MAX);
                match store.take_expired_sessions(now_millis(), more).await {
                    Ok(more) => taken.extend(more),
                    Err(error) => {
                        // What the cleanup or a save took waits for the next call.
                        let mut forgotten = store.forgotten.lock().unwrap_or_else(PoisonError::into_inner);
                        for id in taken.into_iter().rev() {
                            forgotten.push_front(id);
                        }
                        return Err(error);
                    }
                }
            }
            Ok(taken.into_iter().map(|id| (id, Forgotten::Expired)).collect())
        })
    }

    fn find<'a>(&'a self, is: &'a IsSession<'a>) -> BoxFuture<'a, bails::Result<Option<SessionId>>> {
        Box::pin(async move {
            let now = now_millis();
            let mut after = String::new();
            loop {
                let ids = D::Database::fetch_texts(
                    &self.store.pool,
                    &self.store.statements.list_sessions,
                    vec![Value::Text(after), Value::Int(now), Value::Int(LISTED)],
                )
                .await
                .map_err(|error| Error::internal("the database store cannot list the sessions", error))?;
                let Some(last) = ids.last().cloned() else {
                    return Ok(None);
                };
                after = last;
                if let Some(found) = ids.into_iter().map(SessionId::new).find(|id| is(id)) {
                    return Ok(Some(found));
                }
            }
        })
    }
}

/// The statements of a store, for its tables, with the parameters as its dialect writes them.
#[derive(Debug)]
struct Statements {
    create: Vec<String>,
    upsert: String,
    load: String,
    saves: String,
    trim_versions: String,
    remove_page: String,
    remove_session: String,
    renew_lease: String,
    take_lease: String,
    release_lease: String,
    delete_expired: String,
    save_session: SessionSaving,
    replace_session: String,
    load_session: String,
    remove_session_data: String,
    take_expired_sessions: SessionTaking,
    take_expired_session: String,
    take_session: String,
    list_sessions: String,
    spend: Spending,
    read_render: String,
    keep_state: String,
    keep_render: String,
    remove_page_renders: String,
    remove_session_renders: String,
    delete_expired_renders: String,
    spend_mark: String,
    note_mark: String,
    noted_mark: String,
    delete_expired_marks: String,
}

impl Statements {
    fn new<D: Dialect>(table: &str, sessions: &str, renders: &str, spent: &str) -> Self {
        let lease = "session_id = ? AND instance = 0 AND version = 0";
        let marks = D::spent_table(spent);
        Self {
            create: [
                D::create_table(table),
                D::create_session_table(sessions),
                D::create_render_table(renders),
                marks.create,
            ]
            .concat(),
            upsert: numbered::<D>(&D::upsert(table)),
            load: numbered::<D>(&format!(
                "SELECT state FROM {table} WHERE session_id = ? AND instance = ? AND version = ? AND expires_at > ?"
            )),
            saves: numbered::<D>(&format!(
                "SELECT instance, saved_at FROM {table} WHERE session_id = ? ORDER BY saved_at DESC"
            )),
            trim_versions: numbered::<D>(&format!(
                "DELETE FROM {table} WHERE session_id = ? AND instance = ? AND saved_at <= ?"
            )),
            remove_page: numbered::<D>(&format!("DELETE FROM {table} WHERE session_id = ? AND instance = ?")),
            remove_session: numbered::<D>(&format!("DELETE FROM {table} WHERE session_id = ?")),
            renew_lease: numbered::<D>(&format!(
                "UPDATE {table} SET expires_at = ?, saved_at = ? WHERE {lease} AND expires_at <= ?"
            )),
            take_lease: numbered::<D>(&format!("INSERT INTO {table} ({COLUMNS}) VALUES (?, 0, 0, ?, ?, ?)")),
            release_lease: numbered::<D>(&format!(
                "UPDATE {table} SET expires_at = ? WHERE {lease} AND expires_at = ?"
            )),
            delete_expired: numbered::<D>(&D::delete_expired(table)),
            save_session: match D::save_session(sessions) {
                SessionSaving::Conditional(upsert) => SessionSaving::Conditional(numbered::<D>(&upsert)),
                SessionSaving::DeleteFirst(upsert) => SessionSaving::DeleteFirst(numbered::<D>(&upsert)),
            },
            replace_session: numbered::<D>(&format!(
                "UPDATE {sessions} SET data = ?, expires_at = ? WHERE session_id = ? AND expires_at > ?"
            )),
            load_session: numbered::<D>(&format!(
                "SELECT data FROM {sessions} WHERE session_id = ? AND expires_at > ?"
            )),
            remove_session_data: numbered::<D>(&format!("DELETE FROM {sessions} WHERE session_id = ?")),
            take_expired_sessions: match D::take_expired_sessions(sessions) {
                SessionTaking::Returning(take) => SessionTaking::Returning(numbered::<D>(&take)),
                SessionTaking::SelectThenDelete(select) => SessionTaking::SelectThenDelete(numbered::<D>(&select)),
            },
            take_expired_session: numbered::<D>(&format!(
                "DELETE FROM {sessions} WHERE session_id = ? AND expires_at <= ?"
            )),
            take_session: numbered::<D>(&format!(
                "DELETE FROM {sessions} WHERE session_id = ? AND expires_at > ?"
            )),
            list_sessions: numbered::<D>(&format!(
                "SELECT session_id FROM {sessions} WHERE session_id > ? AND expires_at > ? ORDER BY session_id LIMIT ?"
            )),
            spend: match D::spend(renders, table) {
                Spending::Returning(spend) => Spending::Returning(numbered::<D>(&spend)),
                Spending::ProbeThenInsert { probe, insert } => Spending::ProbeThenInsert {
                    probe: numbered::<D>(&probe),
                    insert: numbered::<D>(&insert),
                },
            },
            read_render: numbered::<D>(&format!(
                "SELECT {} FROM {renders} WHERE session_id = ? AND instance = ? AND render_id = ?",
                dialect::spent_version()
            )),
            keep_state: numbered::<D>(&format!(
                "UPDATE {table} SET expires_at = CASE WHEN expires_at < ? THEN ? ELSE expires_at END, saved_at = ? \
                 WHERE session_id = ? AND instance = ? AND version = ? AND expires_at > ?"
            )),
            keep_render: numbered::<D>(&format!(
                "UPDATE {renders} SET kept = ? WHERE session_id = ? AND instance = ? AND render_id = ? AND rendered = ?"
            )),
            remove_page_renders: numbered::<D>(&format!("DELETE FROM {renders} WHERE session_id = ? AND instance = ?")),
            remove_session_renders: numbered::<D>(&format!("DELETE FROM {renders} WHERE session_id = ?")),
            // Its unique key on the version makes the states' cleanup statement fit it too.
            delete_expired_renders: numbered::<D>(&D::delete_expired(renders)),
            spend_mark: numbered::<D>(&marks.spend),
            note_mark: numbered::<D>(&format!(
                "UPDATE {spent} SET note = ?, expires_at = ? WHERE spent_id = ?"
            )),
            noted_mark: numbered::<D>(&format!(
                "SELECT note FROM {spent} WHERE spent_id = ? AND note IS NOT NULL"
            )),
            delete_expired_marks: numbered::<D>(&marks.delete_expired),
        }
    }
}

/// `name`, when it is a table's name the statements can hold as it is.
pub(crate) fn checked(name: &str) -> &str {
    let mut chars = name.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    assert!(
        valid,
        "a table's name is letters, digits and underscores, starting with a letter or an underscore: {name:?}"
    );
    name
}

/// Creates the table `name`, of the schema `schema`, or of the one new tables go to when it is empty, with `statement`,
/// unless it is there (#1793). A user who may not create tables gets no error when it is.
pub(crate) async fn create_unless_there<D: Dialect>(
    pool: &Pool<D::Database>,
    schema: &str,
    name: &str,
    statement: &str,
) -> bails::Result<()> {
    if let Some(find) = D::find_table() {
        let values = vec![Value::Text(schema.to_owned()), Value::Text(name.to_owned())];
        let found = D::Database::fetch_texts(pool, find, values)
            .await
            .map_err(|error| Error::internal(format!("cannot find out whether the table {name} is there"), error))?;
        if !found.is_empty() {
            return Ok(());
        }
    }
    D::Database::execute(pool, statement, Vec::new())
        .await
        .map_err(|error| {
            Error::internal(
                format!(
                    "the table {name} is not there and cannot be created: the user of the database needs the right to \
                     create tables, or another user has to create it first"
                ),
                error,
            )
        })?;
    Ok(())
}

/// An error unless the tables can hold the session id.
fn check_length(session: &SessionId) -> bails::Result<()> {
    if session.as_str().len() > SESSION_ID_LEN {
        return Err(Error::new(
            ErrorKind::Internal,
            format!("the database store keeps session ids of up to {SESSION_ID_LEN} characters"),
        ));
    }
    Ok(())
}

/// `sql` with each `?` written as the dialect writes its parameters.
pub(crate) fn numbered<D: Dialect>(sql: &str) -> String {
    let mut written = String::with_capacity(sql.len() + 8);
    let mut n = 0;
    for c in sql.chars() {
        if c == '?' {
            n += 1;
            written.push_str(&D::parameter(n));
        } else {
            written.push(c);
        }
    }
    written
}

/// The page instance and the version a token names: `<instance>.<version>`.
fn parse(token: &StateToken) -> Option<(InstanceId, u32)> {
    let (instance, version) = token.as_str().split_once('.')?;
    Some((InstanceId(instance.parse().ok()?), version.parse().ok()?))
}

/// A version number the renders' table gave (#176); an error past those a version can have.
fn version_number(version: i64) -> bails::Result<u32> {
    u32::try_from(version).map_err(|_| {
        Error::new(
            ErrorKind::Internal,
            "the page instance has had as many versions as their numbers can count",
        )
    })
}

/// A page instance as a `BIGINT`: the same 64 bits, read as signed.
fn instance(instance: InstanceId) -> i64 {
    i64::from_ne_bytes(instance.0.to_ne_bytes())
}

fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

fn now_millis() -> i64 {
    millis(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default())
}

fn now_micros() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_micros()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_names_an_instance_and_a_version() {
        assert_eq!(
            parse(&StateToken::new("18446744073709551615.7")),
            Some((InstanceId(u64::MAX), 7))
        );
        for token in ["", "1", "1.", ".1", "x.1", "1.x", "1.2.3", "-1.2", "1.4294967296"] {
            assert_eq!(parse(&StateToken::new(token)), None, "{token}");
        }
    }

    #[test]
    fn a_page_instance_keeps_its_64_bits_in_a_bigint() {
        assert_eq!(instance(InstanceId(u64::MAX)), -1);
        assert_eq!(instance(InstanceId(1 << 63)), i64::MIN);
        assert_eq!(instance(InstanceId(42)), 42);
    }

    #[cfg(feature = "postgres")]
    #[test]
    fn postgres_numbers_its_parameters() {
        assert_eq!(numbered::<Postgres>("a = ? AND b = ? OR c"), "a = $1 AND b = $2 OR c");
        let statements = Statements::new::<Postgres>("states", "sessions", "renders", "spent");
        assert_eq!(
            statements.load,
            "SELECT state FROM states WHERE session_id = $1 AND instance = $2 AND version = $3 AND expires_at > $4"
        );
        assert!(
            statements.upsert.contains("VALUES ($1, $2, $3, $4, $5, $6)"),
            "{}",
            statements.upsert
        );
    }

    #[cfg(any(feature = "postgres", feature = "sqlite", feature = "mysql"))]
    #[test]
    fn the_crate_documents_each_dialects_table() {
        fn words(text: &str) -> String {
            text.split_whitespace().collect::<Vec<_>>().join(" ")
        }

        let docs: Vec<&str> = include_str!("lib.rs")
            .lines()
            .filter_map(|line| line.strip_prefix("//!"))
            .collect();
        let docs = words(&docs.join(" "));
        let mut tables: Vec<Vec<String>> = Vec::new();
        #[cfg(feature = "postgres")]
        tables.push(
            Statements::new::<Postgres>(
                DEFAULT_TABLE,
                DEFAULT_SESSION_TABLE,
                DEFAULT_RENDER_TABLE,
                DEFAULT_SPENT_TABLE,
            )
            .create,
        );
        #[cfg(feature = "sqlite")]
        tables.push(
            Statements::new::<Sqlite>(
                DEFAULT_TABLE,
                DEFAULT_SESSION_TABLE,
                DEFAULT_RENDER_TABLE,
                DEFAULT_SPENT_TABLE,
            )
            .create,
        );
        #[cfg(feature = "mysql")]
        tables.push(
            Statements::new::<MySql>(
                DEFAULT_TABLE,
                DEFAULT_SESSION_TABLE,
                DEFAULT_RENDER_TABLE,
                DEFAULT_SPENT_TABLE,
            )
            .create,
        );
        for statement in tables.iter().flatten() {
            assert!(docs.contains(&format!("{};", words(statement))), "{statement}");
        }
    }
}
