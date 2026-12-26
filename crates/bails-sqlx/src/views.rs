//! The saved views of the lists of an application's screens (#903) in a table of its database, so that they outlive
//! the server: [`ViewTable`], on a table [`create_saved_views`] creates. A view is a text the widgets write, kept with
//! the key of its list, its id, its owner, its name and whether it is shared.
//!
//! ```
//! # #[cfg(feature = "sqlite")]
//! # async fn example(pool: bails_sqlx::sqlx::SqlitePool) -> bails::Result<()> {
//! use bails_sqlx::Sqlite;
//! use bails_sqlx::views::{SavedRow, ViewTable, create_saved_views};
//!
//! create_saved_views::<Sqlite>(&pool, "saved_view").await?;
//! let views = ViewTable::<Sqlite>::new(pool, "saved_view");
//! views
//!     .put(SavedRow {
//!         panel: "people".to_owned(),
//!         id: "1".to_owned(),
//!         owner: "ada".to_owned(),
//!         name: "Mine".to_owned(),
//!         shared: false,
//!         saved: "{}".to_owned(),
//!     })
//!     .await?;
//! assert_eq!(views.list("people", Some("ada"), 100).await?, ["{}"]);
//! # Ok(())
//! # }
//! ```

use std::fmt;
use std::marker::PhantomData;

use bails::{Error, ErrorKind, Result};
use sqlx::Pool;

use crate::sql::{Sql, Value};
use crate::{Dialect, checked, create_unless_there, numbered};

/// The most characters of a list's key, a view's id, a user's name and a view's name that the table holds.
pub const MOST_KEY: usize = 255;

/// The most bytes of a view's text that the table keeps.
pub const MOST_SAVED_BYTES: usize = 1 << 20;

/// What sets one SQL database apart from another for [`ViewTable`]: the type of the column of a view's text.
pub trait ViewsDialect: Dialect {
    /// A text column that holds [`MOST_SAVED_BYTES`].
    fn long_text() -> &'static str;
}

#[cfg(feature = "sqlite")]
impl ViewsDialect for crate::Sqlite {
    fn long_text() -> &'static str {
        "TEXT"
    }
}

#[cfg(feature = "postgres")]
impl ViewsDialect for crate::Postgres {
    fn long_text() -> &'static str {
        "TEXT"
    }
}

/// `TEXT` holds 64 KiB alone.
#[cfg(feature = "mysql")]
impl ViewsDialect for crate::MySql {
    fn long_text() -> &'static str {
        "MEDIUMTEXT"
    }
}

/// The statement that creates the table `table` of [`ViewTable`], unless it is there: the list's key, the view's id, its owner, its name,
/// whether it is shared (1) or not (0), and its text, keyed by the list and the id.
///
/// # Panics
///
/// When `table` is not letters, digits and underscores, starting with a letter or an underscore.
pub fn saved_view_table<D: ViewsDialect>(table: &str) -> String {
    format!(
        "CREATE TABLE IF NOT EXISTS {} (panel VARCHAR({MOST_KEY}) NOT NULL, id VARCHAR({MOST_KEY}) NOT NULL, \
         owned_by VARCHAR({MOST_KEY}) NOT NULL, view_name VARCHAR({MOST_KEY}) NOT NULL, is_shared BIGINT NOT NULL, \
         saved {} NOT NULL, PRIMARY KEY (panel, id))",
        checked(table),
        D::long_text()
    )
}

/// Creates the table `table` of [`ViewTable`] in the database of `pool` with [`saved_view_table`], unless it is there.
/// When it is, the user of the database needs no right to create tables, which PostgreSQL, MySQL and MariaDB ask for the
/// statement alone (#1793).
///
/// # Errors
///
/// When the table is not there and the database refuses to create it, or does not answer.
///
/// # Panics
///
/// As [`saved_view_table`].
pub async fn create_saved_views<D: ViewsDialect>(pool: &Pool<D::Database>, table: &str) -> Result<()> {
    let statement = saved_view_table::<D>(table);
    create_unless_there::<D>(pool, "", &D::unquoted(table), &statement).await
}

/// A saved view, as [`ViewTable`] keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedRow {
    /// The key of the list it is a view of.
    pub panel: String,
    /// Its id, unique in its list.
    pub id: String,
    /// Who saved it, as the application names its users.
    pub owner: String,
    /// Its name.
    pub name: String,
    /// Whether users other than its owner see it.
    pub shared: bool,
    /// What the view is, as the widgets write it.
    pub saved: String,
}

/// The saved views in a table of the application's database, which [`saved_view_table`] creates. It keeps what it is
/// given: the widgets check who reads, writes and deletes the views.
pub struct ViewTable<D: Dialect> {
    pool: Pool<D::Database>,
    list_own: String,
    list_shared: String,
    find: String,
    update: String,
    insert: String,
    remove: String,
    dialect: PhantomData<D>,
}

impl<D: Dialect> fmt::Debug for ViewTable<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ViewTable")
            .field("find", &self.find)
            .finish_non_exhaustive()
    }
}

impl<D: Dialect> ViewTable<D> {
    /// The views in the table `table` of `pool`'s database.
    ///
    /// # Panics
    ///
    /// When `table` is not letters, digits and underscores, starting with a letter or an underscore.
    pub fn new(pool: Pool<D::Database>, table: &str) -> Self {
        let table = checked(table);
        Self {
            pool,
            list_own: numbered::<D>(&format!(
                "SELECT saved FROM {table} WHERE panel = ? AND (is_shared = 1 OR owned_by = ?) \
                 ORDER BY CASE WHEN owned_by = ? THEN 0 ELSE 1 END, view_name, id LIMIT ?"
            )),
            list_shared: numbered::<D>(&format!(
                "SELECT saved FROM {table} WHERE panel = ? AND is_shared = 1 ORDER BY view_name, id LIMIT ?"
            )),
            find: numbered::<D>(&format!("SELECT saved FROM {table} WHERE panel = ? AND id = ?")),
            update: numbered::<D>(&format!(
                "UPDATE {table} SET owned_by = ?, view_name = ?, is_shared = ?, saved = ? WHERE panel = ? AND id = ?"
            )),
            insert: numbered::<D>(&format!(
                "INSERT INTO {table} (owned_by, view_name, is_shared, saved, panel, id) VALUES (?, ?, ?, ?, ?, ?)"
            )),
            remove: numbered::<D>(&format!("DELETE FROM {table} WHERE panel = ? AND id = ?")),
            dialect: PhantomData,
        }
    }

    /// The texts of up to `most` views of the list `panel`: those `user` owns first, then those others share, each
    /// group by name.
    pub async fn list(&self, panel: &str, user: Option<&str>, most: usize) -> Result<Vec<String>> {
        let most = Value::Int(i64::try_from(most).unwrap_or(i64::MAX));
        let (sql, values) = match user {
            Some(user) => (
                &self.list_own,
                vec![
                    Value::Text(panel.to_owned()),
                    Value::Text(user.to_owned()),
                    Value::Text(user.to_owned()),
                    most,
                ],
            ),
            None => (&self.list_shared, vec![Value::Text(panel.to_owned()), most]),
        };
        self.read(sql, values).await
    }

    /// The text of the view of the list `panel` whose id is `id`, if any.
    pub async fn find(&self, panel: &str, id: &str) -> Result<Option<String>> {
        let values = vec![Value::Text(panel.to_owned()), Value::Text(id.to_owned())];
        Ok(self.read(&self.find, values).await?.into_iter().next())
    }

    /// Keeps `row`, in place of the one of its list with its id: an error for a key, an id or a name past
    /// [`MOST_KEY`] characters, or a text past [`MOST_SAVED_BYTES`].
    pub async fn put(&self, row: SavedRow) -> Result<()> {
        let keys = [&row.panel, &row.id, &row.owner, &row.name];
        if keys.iter().any(|key| key.chars().count() > MOST_KEY) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("the view table keeps keys, ids and names of up to {MOST_KEY} characters"),
            ));
        }
        if row.saved.len() > MOST_SAVED_BYTES {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("the view table keeps views of up to {MOST_SAVED_BYTES} bytes"),
            ));
        }
        let values = vec![
            Value::Text(row.owner),
            Value::Text(row.name),
            Value::Int(i64::from(row.shared)),
            Value::Text(row.saved),
            Value::Text(row.panel),
            Value::Text(row.id),
        ];
        if self.update(values.clone()).await? > 0 {
            return Ok(());
        }
        match D::Database::execute(&self.pool, &self.insert, values.clone()).await {
            Ok(_) => Ok(()),
            // Another request inserted the same view first: this one is the later.
            Err(error) => match self.update(values).await? {
                0 => Err(Error::internal("the view table cannot save a view", error)),
                _ => Ok(()),
            },
        }
    }

    /// Forgets the view of the list `panel` whose id is `id`.
    pub async fn remove(&self, panel: &str, id: &str) -> Result<()> {
        let values = vec![Value::Text(panel.to_owned()), Value::Text(id.to_owned())];
        D::Database::execute(&self.pool, &self.remove, values)
            .await
            .map(drop)
            .map_err(|error| Error::internal("the view table cannot delete a view", error))
    }

    async fn read(&self, sql: &str, values: Vec<Value>) -> Result<Vec<String>> {
        D::Database::fetch_texts(&self.pool, sql, values)
            .await
            .map_err(|error| Error::internal("the view table cannot read views", error))
    }

    async fn update(&self, values: Vec<Value>) -> Result<u64> {
        D::Database::execute(&self.pool, &self.update, values)
            .await
            .map_err(|error| Error::internal("the view table cannot save a view", error))
    }
}
