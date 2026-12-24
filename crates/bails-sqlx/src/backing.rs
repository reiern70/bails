//! A backing in a SQL database (#568), behind a [`BackedStore`](bails::state::BackedStore).

use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use bails::state::{BackedVersion, Backing, BackingLimits, Found, InstanceId, Record, SessionId, Spending, StateKey};
use bails::{BoxFuture, Error};
use bytes::Bytes;
use sqlx::Pool;

use crate::dialect::{COLUMNS, Dialect};
use crate::sql::{Sql, Value};
use crate::{check_length, checked, instance, now_millis, numbered};

/// The backing's table's name, unless the application names another.
pub const DEFAULT_BACKING_TABLE: &str = "bails_backing";

/// The version of a page's row that holds its spending, which no version's number is.
const SPENDING: i64 = -1;

/// How many times a spending's write tries again when another inserted its row at the same time.
const TRIES: usize = 4;

/// A [`DatabaseBacking`] on PostgreSQL.
#[cfg(feature = "postgres")]
pub type PostgresBacking = DatabaseBacking<crate::Postgres>;

/// A [`DatabaseBacking`] on SQLite.
#[cfg(feature = "sqlite")]
pub type SqliteBacking = DatabaseBacking<crate::Sqlite>;

/// A [`DatabaseBacking`] on MySQL or MariaDB.
#[cfg(feature = "mysql")]
pub type MySqlBacking = DatabaseBacking<crate::MySql>;

/// Keeps the versions of the pages in a table of a SQL database (#568), with the columns of the states' table: a row
/// for each version, `saved_at` the stamp of its write, and one of version `-1` for each page, its spending, `saved_at`
/// the spending's stamp and `expires_at` the latest of its versions'. Written in the request, or behind
/// [`Queued`](bails::state::Queued). With several servers, sticky sessions: a server that takes a session over finds
/// its pages.
///
/// It is cheap to clone: the clones share the pool.
pub struct DatabaseBacking<D: Dialect> {
    pool: Pool<D::Database>,
    table: Arc<str>,
    statements: Arc<Statements>,
    limits: BackingLimits,
    batch: u32,
    dialect: PhantomData<fn() -> D>,
}

impl<D: Dialect> Clone for DatabaseBacking<D> {
    fn clone(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            table: self.table.clone(),
            statements: self.statements.clone(),
            limits: self.limits,
            batch: self.batch,
            dialect: PhantomData,
        }
    }
}

impl<D: Dialect> fmt::Debug for DatabaseBacking<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DatabaseBacking")
            .field("database", &<D::Database as sqlx::Database>::NAME)
            .field("table", &self.table)
            .field("limits", &self.limits)
            .field("batch", &self.batch)
            .finish_non_exhaustive()
    }
}

impl<D: Dialect> DatabaseBacking<D> {
    /// A backing on the application's pool, in the table `bails_backing`, with the
    /// [default limits](BackingLimits::default).
    pub fn new(pool: Pool<D::Database>) -> Self {
        crate::tls::warn_if_undecided::<D>(&pool);
        Self {
            pool,
            table: Arc::from(DEFAULT_BACKING_TABLE),
            statements: Arc::new(Statements::new::<D>(DEFAULT_BACKING_TABLE)),
            limits: BackingLimits::default(),
            batch: 1000,
            dialect: PhantomData,
        }
    }

    /// A backing on a pool of its own, opened with `sqlx`'s defaults for `url`. Without a mode that
    /// requires TLS the connection may not be encrypted: see [the crate](crate#encrypted-connections).
    pub async fn connect(url: &str) -> bails::Result<Self> {
        let pool = Pool::connect(url)
            .await
            .map_err(|error| Error::internal("the database backing cannot connect to its database", error))?;
        Ok(Self::new(pool))
    }

    /// Keeps the pages in the table `name`.
    ///
    /// # Panics
    ///
    /// When `name` is not letters, digits and underscores, starting with a letter or an underscore.
    pub fn table(mut self, name: &str) -> Self {
        self.table = Arc::from(checked(name));
        self.statements = Arc::new(Statements::new::<D>(&self.table));
        self
    }

    /// Keeps as much as `limits` says; each is at least 1.
    pub fn limits(mut self, limits: BackingLimits) -> Self {
        self.limits = BackingLimits {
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

    /// The statements that create its table and its index, unless they are there, for the application's own
    /// migrations; [`create_table`](Self::create_table) runs them.
    pub fn create_table_statements(&self) -> &[String] {
        &self.statements.create
    }

    /// Creates its table and its index, unless they are there.
    pub async fn create_table(&self) -> bails::Result<()> {
        for statement in &self.statements.create {
            D::Database::execute(&self.pool, statement, Vec::new())
                .await
                .map_err(|error| Error::internal("the database backing cannot create its table", error))?;
        }
        Ok(())
    }

    async fn write_now(&self, record: Record) -> Result<(), sqlx::Error> {
        let session = record.key.session.as_str();
        let page = instance(record.key.instance);
        let stamp = i64::try_from(record.spending.stamp).unwrap_or(i64::MAX);
        let expires = i64::try_from(record.expires).unwrap_or(i64::MAX);
        // The spending first: a write that stops halfway never leaves a render unspent.
        self.write_spending(session, page, stamp, expires, record.spending.to_bytes())
            .await?;
        D::Database::execute(
            &self.pool,
            &self.statements.upsert,
            vec![
                Value::Text(session.to_owned()),
                Value::Int(page),
                Value::Int(i64::from(record.key.version)),
                Value::Bytes(Vec::from(record.state)),
                Value::Int(expires),
                Value::Int(stamp),
            ],
        )
        .await?;
        // A page holds no more versions than it had writes.
        if record.spending.stamp > self.limits.versions_per_page as u64 {
            self.trim_versions(session, page).await?;
        }
        // A page's first write is the one that can make a session's pages more than they may be.
        if record.spending.stamp <= 1 {
            self.trim_pages(session, page).await?;
        }
        Ok(())
    }

    /// Writes a page's spending unless its row holds one of a higher stamp, and renews the row's expiry.
    async fn write_spending(
        &self,
        session: &str,
        page: i64,
        stamp: i64,
        expires: i64,
        spending: Vec<u8>,
    ) -> Result<(), sqlx::Error> {
        for _ in 0..TRIES {
            let updated = D::Database::execute(
                &self.pool,
                &self.statements.update_spending,
                vec![
                    Value::Int(stamp),
                    Value::Bytes(spending.clone()),
                    Value::Int(expires),
                    Value::Int(expires),
                    Value::Int(stamp),
                    Value::Int(stamp),
                    Value::Text(session.to_owned()),
                    Value::Int(page),
                ],
            )
            .await?;
            if updated > 0 {
                return Ok(());
            }
            let inserted = D::Database::execute(
                &self.pool,
                &self.statements.insert_spending,
                vec![
                    Value::Text(session.to_owned()),
                    Value::Int(page),
                    Value::Bytes(spending.clone()),
                    Value::Int(expires),
                    Value::Int(stamp),
                ],
            )
            .await;
            match inserted {
                Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {}
                inserted => return inserted.map(drop),
            }
        }
        Err(sqlx::Error::Protocol(
            "a page's spending kept being inserted by another at the same time".to_owned(),
        ))
    }

    /// Removes the versions of a page written longest ago, past the limit.
    async fn trim_versions(&self, session: &str, page: i64) -> Result<(), sqlx::Error> {
        let versions = D::Database::fetch_pairs(
            &self.pool,
            &self.statements.versions,
            vec![Value::Text(session.to_owned()), Value::Int(page)],
        )
        .await?;
        if let Some((_, stamp)) = versions.get(self.limits.versions_per_page) {
            D::Database::execute(
                &self.pool,
                &self.statements.trim_versions,
                vec![Value::Text(session.to_owned()), Value::Int(page), Value::Int(*stamp)],
            )
            .await?;
        }
        Ok(())
    }

    /// Removes the pages of `session` written longest ago, but `newest`, past the limit.
    async fn trim_pages(&self, session: &str, newest: i64) -> Result<(), sqlx::Error> {
        let pages = D::Database::fetch_pairs(
            &self.pool,
            &self.statements.pages,
            vec![Value::Text(session.to_owned())],
        )
        .await?;
        let others = self.limits.pages_per_session - 1;
        for (page, _) in pages.iter().filter(|(page, _)| *page != newest).skip(others) {
            D::Database::execute(
                &self.pool,
                &self.statements.remove_page,
                vec![Value::Text(session.to_owned()), Value::Int(*page)],
            )
            .await?;
        }
        Ok(())
    }

    async fn read_now(&self, key: &StateKey) -> bails::Result<Found> {
        let rows = D::Database::fetch_int_int_bytes(
            &self.pool,
            &self.statements.read,
            vec![
                Value::Text(key.session.as_str().to_owned()),
                Value::Int(instance(key.instance)),
                Value::Int(i64::from(key.version)),
                Value::Int(now_millis()),
            ],
        )
        .await
        .map_err(|error| Error::internal("the database backing cannot read a page's version", error))?;
        let mut found = Found::default();
        for (version, expires, bytes) in rows {
            if version == SPENDING {
                found.spending = Some(Spending::from_bytes(&bytes)?);
            } else {
                found.version = Some(BackedVersion {
                    state: Bytes::from(bytes),
                    expires: u64::try_from(expires).unwrap_or(0),
                });
            }
        }
        Ok(found)
    }

    /// Every version of `session` that did not expire, each page's in the order of the stamps of their writes (#578).
    async fn pages_now(&self, session: &SessionId) -> bails::Result<Vec<Record>> {
        let rows = D::Database::fetch_ints_bytes(
            &self.pool,
            &self.statements.session_pages,
            vec![Value::Text(session.as_str().to_owned()), Value::Int(now_millis())],
        )
        .await
        .map_err(|error| Error::internal("the database backing cannot read a session's pages", error))?;
        let mut records = Vec::new();
        let mut page: Option<(i64, Spending)> = None;
        // The rows of a page come together, its spending first, then its versions by the stamps of their writes.
        for ([instance, version, expires, stamp], bytes) in rows {
            if version == SPENDING {
                page = Some((instance, Spending::from_bytes(&bytes)?));
                continue;
            }
            let Some((_, spending)) = page.as_ref().filter(|(of, _)| *of == instance) else {
                continue;
            };
            records.push(Record {
                key: StateKey {
                    session: session.clone(),
                    instance: InstanceId(u64::from_ne_bytes(instance.to_ne_bytes())),
                    version: u32::try_from(version).unwrap_or_default(),
                    tab: None,
                },
                state: Bytes::from(bytes),
                expires: u64::try_from(expires).unwrap_or(0),
                spending: Spending {
                    stamp: u64::try_from(stamp).unwrap_or(0),
                    ..spending.clone()
                },
            });
        }
        Ok(records)
    }

    async fn clean_up_now(&self) -> Result<(), sqlx::Error> {
        let now = now_millis();
        loop {
            let deleted = D::Database::execute(
                &self.pool,
                &self.statements.delete_expired,
                vec![Value::Int(now), Value::Int(i64::from(self.batch))],
            )
            .await?;
            if deleted < u64::from(self.batch) {
                return Ok(());
            }
        }
    }
}

impl<D: Dialect> Backing for DatabaseBacking<D> {
    fn write(&self, record: Record) -> BoxFuture<'_, bails::Result<()>> {
        Box::pin(async move {
            check_length(&record.key.session)?;
            self.write_now(record)
                .await
                .map_err(|error| Error::internal("the database backing cannot write a page's version", error))
        })
    }

    fn read<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, bails::Result<Found>> {
        Box::pin(self.read_now(key))
    }

    fn forget<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, bails::Result<()>> {
        Box::pin(async move {
            D::Database::execute(
                &self.pool,
                &self.statements.forget,
                vec![
                    Value::Text(key.session.as_str().to_owned()),
                    Value::Int(instance(key.instance)),
                    Value::Int(i64::from(key.version)),
                ],
            )
            .await
            .map(drop)
            .map_err(|error| Error::internal("the database backing cannot remove a page's version", error))
        })
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, bails::Result<()>> {
        Box::pin(async move {
            D::Database::execute(
                &self.pool,
                &self.statements.remove_session,
                vec![Value::Text(session.as_str().to_owned())],
            )
            .await
            .map(drop)
            .map_err(|error| Error::internal("the database backing cannot remove a session's pages", error))
        })
    }

    fn clean_up(&self) -> BoxFuture<'_, bails::Result<()>> {
        Box::pin(async move {
            self.clean_up_now()
                .await
                .map_err(|error| Error::internal("the database backing cannot delete what expired", error))
        })
    }

    fn lists_pages(&self) -> bool {
        true
    }

    fn pages<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, bails::Result<Vec<Record>>> {
        Box::pin(self.pages_now(session))
    }
}

#[derive(Debug)]
struct Statements {
    create: Vec<String>,
    upsert: String,
    update_spending: String,
    insert_spending: String,
    versions: String,
    trim_versions: String,
    pages: String,
    remove_page: String,
    forget: String,
    read: String,
    remove_session: String,
    session_pages: String,
    delete_expired: String,
}

impl Statements {
    fn new<D: Dialect>(table: &str) -> Self {
        let spending = format!("session_id = ? AND instance = ? AND version = {SPENDING}");
        Self {
            create: D::create_table(table),
            upsert: numbered::<D>(&D::upsert(table)),
            // MySQL sets the columns in order, each after the last: `saved_at` goes last, read before by the others.
            update_spending: numbered::<D>(&format!(
                "UPDATE {table} SET state = CASE WHEN saved_at <= ? THEN ? ELSE state END, \
                 expires_at = CASE WHEN expires_at < ? THEN ? ELSE expires_at END, \
                 saved_at = CASE WHEN saved_at <= ? THEN ? ELSE saved_at END WHERE {spending}"
            )),
            insert_spending: numbered::<D>(&format!(
                "INSERT INTO {table} ({COLUMNS}) VALUES (?, ?, {SPENDING}, ?, ?, ?)"
            )),
            versions: numbered::<D>(&format!(
                "SELECT version, saved_at FROM {table} WHERE session_id = ? AND instance = ? AND version >= 0 \
                 ORDER BY saved_at DESC"
            )),
            trim_versions: numbered::<D>(&format!(
                "DELETE FROM {table} WHERE session_id = ? AND instance = ? AND version >= 0 AND saved_at <= ?"
            )),
            pages: numbered::<D>(&format!(
                "SELECT instance, expires_at FROM {table} WHERE session_id = ? AND version = {SPENDING} \
                 ORDER BY expires_at DESC"
            )),
            remove_page: numbered::<D>(&format!("DELETE FROM {table} WHERE session_id = ? AND instance = ?")),
            forget: numbered::<D>(&format!(
                "DELETE FROM {table} WHERE session_id = ? AND instance = ? AND version = ?"
            )),
            read: numbered::<D>(&format!(
                "SELECT version, expires_at, state FROM {table} WHERE session_id = ? AND instance = ? \
                 AND (version = {SPENDING} OR version = ?) AND expires_at > ?"
            )),
            remove_session: numbered::<D>(&format!("DELETE FROM {table} WHERE session_id = ?")),
            // A page's spending, of version -1, comes before its versions, and expires with the last of them.
            session_pages: numbered::<D>(&format!(
                "SELECT instance, version, expires_at, saved_at, state FROM {table} WHERE session_id = ? \
                 AND expires_at > ? ORDER BY instance, version = {SPENDING} DESC, saved_at, version"
            )),
            delete_expired: numbered::<D>(&D::delete_expired(table)),
        }
    }
}
