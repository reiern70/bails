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

    /// How a session is saved without bringing back one whose time ran out (#181): see [`SessionSaving`].
    fn save_session(table: &str) -> SessionSaving;

    /// How the store takes the sessions whose time ran out (#181): see [`SessionTaking`].
    fn take_expired_sessions(table: &str) -> SessionTaking;

    /// The statements that create the renders' table (#176) and its index on `expires_at`, unless they are there: the
    /// columns are `session_id` (a string of up to 64 characters), `instance`, `render_id`, `version`, `expires_at`
    /// (in milliseconds since the Unix epoch), `kept` (the version the render's event kept, `NULL` unless it kept
    /// one, #218) and `rendered` (the version the render is of, #390, `NULL` in a row an older Bails wrote), with the
    /// primary key `(session_id, instance, render_id)` and the unique key `(session_id, instance, version)`.
    fn create_render_table(table: &str) -> Vec<String>;

    /// The statements that spend a render (#176): see [`Spending`].
    fn spend(renders: &str, states: &str) -> Spending;

    /// The statements of the marks of the renders a [`SpentSet`](bails::SpentSet) spent (#198), in the table `table`:
    /// see [`SpentStatements`].
    fn spent_table(table: &str) -> SpentStatements;

    /// The host that `pool` may talk to in the clear, over a network, because nobody chose a mode of TLS (#1671).
    #[doc(hidden)]
    fn undecided_tls(pool: &sqlx::Pool<Self::Database>) -> Option<String> {
        let _ = pool;
        None
    }

    /// The query that gives the name of a table when it is there, whatever the user may do with it (#1793): binds its
    /// schema, empty for the one new tables go to, and its name. `None` where `CREATE TABLE IF NOT EXISTS` asks for no
    /// right when the table is there.
    #[doc(hidden)]
    fn find_table() -> Option<&'static str> {
        None
    }

    /// `name`, written without quotes in a statement, as the database keeps it.
    #[doc(hidden)]
    fn unquoted(name: &str) -> String {
        name.to_owned()
    }
}

/// The statements of the marks of the renders a [`SpentSet`](bails::SpentSet) spent (#198), for a store on a table
/// whose columns are `spent_id` (a string of 32 characters, the primary key), `note` (bytes, `NULL` until a note) and
/// `expires_at` (in milliseconds since the Unix epoch).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpentStatements {
    /// The statements that create the table and its index on `expires_at`, unless they are there.
    pub create: Vec<String>,
    /// Inserts a mark, without a note, unless it is there: binds `spent_id` and `expires_at`. It changes one row when
    /// it inserted the mark; none, or two where the rows changed count a row set to what it was, as in MySQL and
    /// MariaDB, when the mark was there, which it leaves, or whose expiry alone it moves a little, without an error.
    pub spend: String,
    /// Deletes up to a batch of marks whose `expires_at` is at or before a time: binds the time and the batch's size.
    pub delete_expired: String,
}

/// How a dialect spends a render (#176): inserts its row into the renders' table `renders`, with a version number a
/// step higher than the highest of the instance's rows in `renders` and in the states' table `states` and than the
/// version rendered, and the version rendered in `rendered` (#390), unless the render's id or that number has a row
/// already, which it leaves as it is, without an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spending {
    /// One statement does it, and gives the version of the row it inserted, and no row when it inserted none. It binds
    /// `session_id`, `instance`, `render_id`, the step, `expires_at` and `rendered`, then `session_id` and `instance`
    /// for `renders`, again for `states`, and the version rendered.
    Returning(String),
    /// Where a statement cannot give what it inserted, and an `INSERT … SELECT` locks the rows it reads, so that spends
    /// at the same moment deadlock, as in MySQL and MariaDB, two do it. `probe` reads, without locks, the version of
    /// the row of the render's id, `-1` when that row is of another version than the one rendered (#390), or `NULL`
    /// when there is none, and the highest number: it binds the version rendered, `session_id`, `instance` and
    /// `render_id`, then `session_id` and `instance` for `renders`, again for `states`, and the version rendered.
    /// `insert` inserts the row with the number the step higher: it binds `session_id`, `instance`, `render_id`,
    /// `version`, `expires_at` and `rendered`, and the number of rows it changed is 1 when it inserted the row, and
    /// another when it did not.
    ProbeThenInsert {
        /// Reads the render's version and the highest number.
        probe: String,
        /// Inserts the render's row.
        insert: String,
    },
}

/// How a dialect saves a session (#181): it inserts the session's row, or replaces the one with its id, but never
/// writes over a row whose time ran out, which the store takes as forgotten first, so that the application hears of its
/// end even when the browser brings its id back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionSaving {
    /// An upsert that leaves the row with the session's id as it is, and changes none, when it expired: it binds
    /// `session_id`, `data`, `expires_at` and the time now. When it changes none, the store deletes the expired row,
    /// takes it as forgotten, and saves again.
    Conditional(String),
    /// Where the rows an upsert changed do not tell an update from a row left as it was, as in MySQL and MariaDB with
    /// `CLIENT_FOUND_ROWS`, which `sqlx` sets: the store deletes the session's row first when it expired, takes it as
    /// forgotten, then runs this upsert, which binds `session_id`, `data` and `expires_at`.
    DeleteFirst(String),
}

/// How a dialect takes the sessions whose time ran out (#181): it deletes their rows and gives their ids, each to one
/// of the servers that take them at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionTaking {
    /// One statement deletes up to a batch of them and gives their ids: it binds the time now, the batch's size and the
    /// time now again.
    Returning(String),
    /// Where a `DELETE` gives no rows, as in MySQL and MariaDB, this selects the ids of up to a batch of them, binding
    /// the time now and the batch's size, and the store deletes each with its id and `expires_at` at or before the
    /// time now: the one that deleted the row took it.
    SelectThenDelete(String),
}

/// The columns, which every dialect's table has, in this order.
pub(crate) const COLUMNS: &str = "session_id, instance, version, state, expires_at, saved_at";

/// The columns of the renders' table (#176), in this order.
#[cfg(any(feature = "postgres", feature = "sqlite", feature = "mysql"))]
const RENDER_COLUMNS: &str = "session_id, instance, render_id, version, expires_at, rendered";

/// The version a spend reads from the row of a render's id, binding the version rendered: `-1` for another's (#390).
pub(crate) fn spent_version() -> &'static str {
    "CASE WHEN rendered IS NULL OR rendered = ? THEN COALESCE(kept, version) ELSE -1 END"
}

/// The versions a spend (#176) takes the highest of, as a `FROM`: the instance's in `renders` and `states`, and the
/// one rendered, which it binds cast with `cast`.
#[cfg(any(feature = "postgres", feature = "sqlite", feature = "mysql"))]
fn versions(renders: &str, states: &str, cast: &str) -> String {
    format!(
        "FROM (SELECT version AS v FROM {renders} WHERE session_id = ? AND instance = ? \
         UNION ALL SELECT version AS v FROM {states} WHERE session_id = ? AND instance = ? \
         UNION ALL SELECT CAST(? AS {cast}) AS v) AS versions"
    )
}

/// The marks' table (#198) without its closing parenthesis, which is the same in every dialect: `note` is the type of
/// the dialect's bytes.
#[cfg(any(feature = "postgres", feature = "sqlite", feature = "mysql"))]
fn spent_table(table: &str, note: &str) -> String {
    format!(
        "CREATE TABLE IF NOT EXISTS {table} (spent_id VARCHAR(32) NOT NULL PRIMARY KEY, note {note}, \
         expires_at BIGINT NOT NULL"
    )
}

/// The marks of PostgreSQL and SQLite (#198): `ON CONFLICT DO NOTHING` inserts a mark unless it is there.
#[cfg(any(feature = "postgres", feature = "sqlite"))]
fn spent_on_conflict(table: &str, note: &str) -> SpentStatements {
    SpentStatements {
        create: vec![
            format!("{})", spent_table(table, note)),
            format!("CREATE INDEX IF NOT EXISTS {table}_expires_at ON {table} (expires_at)"),
        ],
        spend: format!("INSERT INTO {table} (spent_id, expires_at) VALUES (?, ?) ON CONFLICT (spent_id) DO NOTHING"),
        delete_expired: format!(
            "DELETE FROM {table} WHERE spent_id IN (SELECT spent_id FROM {table} WHERE expires_at <= ? LIMIT ?)"
        ),
    }
}

/// The renders' table (#176) without its closing parenthesis, which is the same in every dialect.
#[cfg(any(feature = "postgres", feature = "sqlite", feature = "mysql"))]
fn render_table(table: &str) -> String {
    format!(
        "CREATE TABLE IF NOT EXISTS {table} (session_id VARCHAR(64) NOT NULL, instance BIGINT NOT NULL, \
         render_id BIGINT NOT NULL, version BIGINT NOT NULL, expires_at BIGINT NOT NULL, kept BIGINT, \
         rendered BIGINT, PRIMARY KEY (session_id, instance, render_id), UNIQUE (session_id, instance, version)"
    )
}

/// PostgreSQL: `BYTEA` for the state, `ON CONFLICT` for the upsert.
#[cfg(feature = "postgres")]
#[derive(Clone, Copy, Debug)]
pub struct Postgres;

#[cfg(feature = "postgres")]
impl Dialect for Postgres {
    type Database = sqlx::Postgres;

    fn undecided_tls(pool: &sqlx::Pool<Self::Database>) -> Option<String> {
        crate::tls::postgres(&pool.connect_options())
    }

    /// `CREATE TABLE IF NOT EXISTS` is refused to a user without the right to create, even when the table is there.
    fn find_table() -> Option<&'static str> {
        Some(
            "SELECT CAST(c.relname AS TEXT) FROM pg_catalog.pg_class c \
             JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
             WHERE CAST(n.nspname AS TEXT) = COALESCE(NULLIF(CAST($1 AS TEXT), ''), CAST(current_schema() AS TEXT)) \
             AND CAST(c.relname AS TEXT) = CAST($2 AS TEXT) AND c.relkind IN ('r', 'p', 'v', 'f')",
        )
    }

    fn unquoted(name: &str) -> String {
        name.to_ascii_lowercase()
    }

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

    fn save_session(table: &str) -> SessionSaving {
        SessionSaving::Conditional(session_on_conflict(table))
    }

    fn take_expired_sessions(table: &str) -> SessionTaking {
        SessionTaking::Returning(sessions_returning(table))
    }

    fn create_render_table(table: &str) -> Vec<String> {
        vec![
            format!("{})", render_table(table)),
            format!("CREATE INDEX IF NOT EXISTS {table}_expires_at ON {table} (expires_at)"),
        ]
    }

    fn spend(renders: &str, states: &str) -> Spending {
        Spending::Returning(format!(
            "INSERT INTO {renders} ({RENDER_COLUMNS}) SELECT ?, ?, ?, MAX(v) + ?, ?, ? {} \
             ON CONFLICT DO NOTHING RETURNING version",
            versions(renders, states, "BIGINT")
        ))
    }

    fn spent_table(table: &str) -> SpentStatements {
        spent_on_conflict(table, "BYTEA")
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

    fn save_session(table: &str) -> SessionSaving {
        SessionSaving::Conditional(session_on_conflict(table))
    }

    fn take_expired_sessions(table: &str) -> SessionTaking {
        SessionTaking::Returning(sessions_returning(table))
    }

    fn create_render_table(table: &str) -> Vec<String> {
        vec![
            format!("{})", render_table(table)),
            format!("CREATE INDEX IF NOT EXISTS {table}_expires_at ON {table} (expires_at)"),
        ]
    }

    fn spend(renders: &str, states: &str) -> Spending {
        // SQLite reads `ON CONFLICT` after a `SELECT` without a `WHERE` as a join's: the `WHERE` tells them apart.
        Spending::Returning(format!(
            "INSERT INTO {renders} ({RENDER_COLUMNS}) SELECT ?, ?, ?, MAX(v) + ?, ?, ? {} \
             WHERE 1 = 1 ON CONFLICT DO NOTHING RETURNING version",
            versions(renders, states, "BIGINT")
        ))
    }

    fn spent_table(table: &str) -> SpentStatements {
        spent_on_conflict(table, "BLOB")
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

    fn undecided_tls(pool: &sqlx::Pool<Self::Database>) -> Option<String> {
        crate::tls::mysql(&pool.connect_options())
    }

    /// As on PostgreSQL. The server lists the tables on which the user has some right.
    fn find_table() -> Option<&'static str> {
        Some(
            "SELECT CAST(table_name AS CHAR) FROM information_schema.tables \
             WHERE table_schema = COALESCE(NULLIF(?, ''), DATABASE()) AND table_name = ?",
        )
    }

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

    fn save_session(table: &str) -> SessionSaving {
        SessionSaving::DeleteFirst(format!(
            "INSERT INTO {table} (session_id, data, expires_at) VALUES (?, ?, ?) ON DUPLICATE KEY UPDATE \
             data = VALUES(data), expires_at = VALUES(expires_at)"
        ))
    }

    fn take_expired_sessions(table: &str) -> SessionTaking {
        SessionTaking::SelectThenDelete(format!("SELECT session_id FROM {table} WHERE expires_at <= ? LIMIT ?"))
    }

    fn create_render_table(table: &str) -> Vec<String> {
        vec![format!(
            "{}, INDEX {table}_expires_at (expires_at))",
            render_table(table)
        )]
    }

    fn spend(renders: &str, states: &str) -> Spending {
        // No `RETURNING` here, and an `INSERT … SELECT` locks the rows it reads, which deadlocks spends of one page at
        // the same moment: a plain `SELECT` reads without locks. `INSERT IGNORE` would hide other errors: a row there
        // already is changed, so the rows changed tell an insert (1) from a row left (2), even with
        // `CLIENT_FOUND_ROWS`, which `sqlx` sets and which counts a row set to what it was as changed. Its expiry moves
        // by a millisecond, which changes nothing.
        Spending::ProbeThenInsert {
            probe: format!(
                "SELECT (SELECT {} FROM {renders} \
                 WHERE session_id = ? AND instance = ? AND render_id = ?), \
                 MAX(v) {}",
                spent_version(),
                versions(renders, states, "SIGNED")
            ),
            insert: format!(
                "INSERT INTO {renders} ({RENDER_COLUMNS}) VALUES (?, ?, ?, ?, ?, ?) \
                 ON DUPLICATE KEY UPDATE expires_at = expires_at + 1"
            ),
        }
    }

    fn spent_table(table: &str) -> SpentStatements {
        // As a render's spend: `INSERT IGNORE` would hide other errors, so a mark there already is changed, its expiry
        // a millisecond later, and the rows changed tell an insert (1) from a mark there (2), even with
        // `CLIENT_FOUND_ROWS`.
        SpentStatements {
            create: vec![format!(
                "{}, INDEX {table}_expires_at (expires_at))",
                spent_table(table, "BLOB")
            )],
            spend: format!(
                "INSERT INTO {table} (spent_id, expires_at) VALUES (?, ?) \
                 ON DUPLICATE KEY UPDATE expires_at = expires_at + 1"
            ),
            delete_expired: format!("DELETE FROM {table} WHERE expires_at <= ? LIMIT ?"),
        }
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
         data = excluded.data, expires_at = excluded.expires_at WHERE {table}.expires_at > ?"
    )
}

/// The expired sessions' rows, deleted and given. PostgreSQL reads a row again when the statement waited for another's
/// lock on it: one deleted meanwhile it skips, so two servers never take the same session, and the second test of
/// `expires_at` keeps one that a save gave more time meanwhile.
#[cfg(any(feature = "postgres", feature = "sqlite"))]
fn sessions_returning(table: &str) -> String {
    format!(
        "DELETE FROM {table} WHERE session_id IN (SELECT session_id FROM {table} WHERE expires_at <= ? LIMIT ?) \
         AND expires_at <= ? RETURNING session_id"
    )
}
