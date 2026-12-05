//! What sets one SQL database apart from another, for the [`DatabaseStore`](crate::DatabaseStore): the tables, the
//! upserts and the cleanup statements. Everything else the store writes once, in SQL every database takes.

use crate::sql::Sql;

/// What the [`DatabaseStore`](crate::DatabaseStore) writes differently for each database.
///
/// The statements take their values as `?`, in the order given; [`parameter`](Dialect::parameter) writes them as the
/// database wants them. `table` is a name the store checked: letters, digits and underscores.
pub trait Dialect: Send + Sync + 'static {
    /// The `sqlx` database.
    type Database: Sql;

    /// How the `n`th parameter of a statement is written, from 1: `?` unless the database numbers them.
    fn parameter(n: usize) -> String {
        let _ = n;
        "?".to_owned()
    }

    /// The statements that create the table and its index on `expires_at`, unless they are there.
    ///
    /// The columns are `session_id` (a string of up to 64 characters), `instance`, `version`, `state` (the bytes),
    /// `expires_at` and `saved_at` (both in time since the Unix epoch, milliseconds and microseconds), with the
    /// primary key `(session_id, instance, version)`.
    fn create_table(table: &str) -> Vec<String>;

    /// Inserts a version, or replaces the one with its key: binds `session_id`, `instance`, `version`, `state`,
    /// `expires_at` and `saved_at`.
    fn upsert(table: &str) -> String;

    /// Deletes up to a batch of rows whose `expires_at` is at or before a time: binds the time and the batch's size.
    fn delete_expired(table: &str) -> String;

    /// The statements that create the sessions' table and its index on `expires_at`, unless they are there: the
    /// columns are `session_id` (a string of up to 64 characters, the primary key), `data` (the bytes) and
    /// `expires_at` (in milliseconds since the Unix epoch).
    fn create_session_table(table: &str) -> Vec<String>;

    /// Inserts a session, or replaces the one with its id: binds `session_id`, `data` and `expires_at`.
    fn upsert_session(table: &str) -> String;

    /// Deletes up to a batch of sessions whose `expires_at` is at or before a time: binds the time and the batch's
    /// size.
    fn delete_expired_sessions(table: &str) -> String;
}

/// The columns, which every dialect's table has, in this order.
pub(crate) const COLUMNS: &str = "session_id, instance, version, state, expires_at, saved_at";

/// PostgreSQL: `BYTEA` for the state, `ON CONFLICT` for the upsert.
#[cfg(feature = "postgres")]
#[derive(Clone, Copy, Debug)]
pub struct Postgres;

#[cfg(feature = "postgres")]
impl Dialect for Postgres {
    type Database = sqlx::Postgres;

    fn parameter(n: usize) -> String {
        format!("${n}")
    }

    fn create_table(table: &str) -> Vec<String> {
        vec![
            format!(
                "CREATE TABLE IF NOT EXISTS {table} (session_id VARCHAR(64) NOT NULL, instance BIGINT NOT NULL, \
                 version BIGINT NOT NULL, state BYTEA NOT NULL, expires_at BIGINT NOT NULL, saved_at BIGINT NOT NULL, \
                 PRIMARY KEY (session_id, instance, version))"
            ),
            format!("CREATE INDEX IF NOT EXISTS {table}_expires_at ON {table} (expires_at)"),
        ]
    }

    fn upsert(table: &str) -> String {
        on_conflict(table)
    }

    fn delete_expired(table: &str) -> String {
        by_key(table)
    }

    fn create_session_table(table: &str) -> Vec<String> {
        vec![
            format!(
                "CREATE TABLE IF NOT EXISTS {table} (session_id VARCHAR(64) NOT NULL PRIMARY KEY, data BYTEA NOT NULL, \
                 expires_at BIGINT NOT NULL)"
            ),
            format!("CREATE INDEX IF NOT EXISTS {table}_expires_at ON {table} (expires_at)"),
        ]
    }

    fn upsert_session(table: &str) -> String {
        session_on_conflict(table)
    }

    fn delete_expired_sessions(table: &str) -> String {
        sessions_by_key(table)
    }
}

/// SQLite: `BLOB` for the state, `ON CONFLICT` for the upsert. With a file, the store is embedded: no server, and the
/// states survive a restart.
#[cfg(feature = "sqlite")]
#[derive(Clone, Copy, Debug)]
pub struct Sqlite;

#[cfg(feature = "sqlite")]
impl Dialect for Sqlite {
    type Database = sqlx::Sqlite;

    fn create_table(table: &str) -> Vec<String> {
        vec![
            format!(
                "CREATE TABLE IF NOT EXISTS {table} (session_id VARCHAR(64) NOT NULL, instance BIGINT NOT NULL, \
                 version BIGINT NOT NULL, state BLOB NOT NULL, expires_at BIGINT NOT NULL, saved_at BIGINT NOT NULL, \
                 PRIMARY KEY (session_id, instance, version))"
            ),
            format!("CREATE INDEX IF NOT EXISTS {table}_expires_at ON {table} (expires_at)"),
        ]
    }

    fn upsert(table: &str) -> String {
        on_conflict(table)
    }

    fn delete_expired(table: &str) -> String {
        by_key(table)
    }

    fn create_session_table(table: &str) -> Vec<String> {
        vec![
            format!(
                "CREATE TABLE IF NOT EXISTS {table} (session_id VARCHAR(64) NOT NULL PRIMARY KEY, data BLOB NOT NULL, \
                 expires_at BIGINT NOT NULL)"
            ),
            format!("CREATE INDEX IF NOT EXISTS {table}_expires_at ON {table} (expires_at)"),
        ]
    }

    fn upsert_session(table: &str) -> String {
        session_on_conflict(table)
    }

    fn delete_expired_sessions(table: &str) -> String {
        sessions_by_key(table)
    }
}

/// MySQL and MariaDB: `LONGBLOB` for the state (a `BLOB` holds only 64 KiB), `ON DUPLICATE KEY UPDATE` for the
/// upsert, and `DELETE … LIMIT` for the cleanup.
#[cfg(feature = "mysql")]
#[derive(Clone, Copy, Debug)]
pub struct MySql;

#[cfg(feature = "mysql")]
impl Dialect for MySql {
    type Database = sqlx::MySql;

    fn create_table(table: &str) -> Vec<String> {
        // MySQL has no `CREATE INDEX IF NOT EXISTS`: the index comes with the table.
        vec![format!(
            "CREATE TABLE IF NOT EXISTS {table} (session_id VARCHAR(64) NOT NULL, instance BIGINT NOT NULL, \
             version BIGINT NOT NULL, state LONGBLOB NOT NULL, expires_at BIGINT NOT NULL, saved_at BIGINT NOT NULL, \
             PRIMARY KEY (session_id, instance, version), INDEX {table}_expires_at (expires_at))"
        )]
    }

    fn upsert(table: &str) -> String {
        // `VALUES()` is what MySQL and MariaDB both take; MySQL 8.0.20 deprecates it, but keeps it.
        format!(
            "INSERT INTO {table} ({COLUMNS}) VALUES (?, ?, ?, ?, ?, ?) ON DUPLICATE KEY UPDATE \
             state = VALUES(state), expires_at = VALUES(expires_at), saved_at = VALUES(saved_at)"
        )
    }

    fn delete_expired(table: &str) -> String {
        format!("DELETE FROM {table} WHERE expires_at <= ? LIMIT ?")
    }

    fn create_session_table(table: &str) -> Vec<String> {
        vec![format!(
            "CREATE TABLE IF NOT EXISTS {table} (session_id VARCHAR(64) NOT NULL PRIMARY KEY, data LONGBLOB NOT NULL, \
             expires_at BIGINT NOT NULL, INDEX {table}_expires_at (expires_at))"
        )]
    }

    fn upsert_session(table: &str) -> String {
        format!(
            "INSERT INTO {table} (session_id, data, expires_at) VALUES (?, ?, ?) ON DUPLICATE KEY UPDATE \
             data = VALUES(data), expires_at = VALUES(expires_at)"
        )
    }

    fn delete_expired_sessions(table: &str) -> String {
        format!("DELETE FROM {table} WHERE expires_at <= ? LIMIT ?")
    }
}

#[cfg(any(feature = "postgres", feature = "sqlite"))]
fn on_conflict(table: &str) -> String {
    format!(
        "INSERT INTO {table} ({COLUMNS}) VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT (session_id, instance, version) DO \
         UPDATE SET state = excluded.state, expires_at = excluded.expires_at, saved_at = excluded.saved_at"
    )
}

#[cfg(any(feature = "postgres", feature = "sqlite"))]
fn by_key(table: &str) -> String {
    format!(
        "DELETE FROM {table} WHERE (session_id, instance, version) IN \
         (SELECT session_id, instance, version FROM {table} WHERE expires_at <= ? LIMIT ?)"
    )
}

#[cfg(any(feature = "postgres", feature = "sqlite"))]
fn session_on_conflict(table: &str) -> String {
    format!(
        "INSERT INTO {table} (session_id, data, expires_at) VALUES (?, ?, ?) ON CONFLICT (session_id) DO UPDATE SET \
         data = excluded.data, expires_at = excluded.expires_at"
    )
}

#[cfg(any(feature = "postgres", feature = "sqlite"))]
fn sessions_by_key(table: &str) -> String {
    format!("DELETE FROM {table} WHERE session_id IN (SELECT session_id FROM {table} WHERE expires_at <= ? LIMIT ?)")
}
