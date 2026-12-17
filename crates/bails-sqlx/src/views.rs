//! The saved views of the CRUD panels of `antilia-widgets` (#903) in a table of the application's database, so that
//! they outlive the server: [`SqlViewStore`], on a table [`saved_view_table`] creates.
//!
//! ```
//! # #[cfg(feature = "sqlite")]
//! # async fn example(pool: bails_sqlx::sqlx::SqlitePool) -> bails::Result<()> {
//! use std::sync::Arc;
//!
//! use antilia_widgets::crud::{SavedViews, ViewStore};
//! use bails_sqlx::Sqlite;
//! use bails_sqlx::views::{SqlViewStore, saved_view_table};
//!
//! bails_sqlx::sqlx::query(&saved_view_table::<Sqlite>("saved_views"))
//!     .execute(&pool)
//!     .await
//!     .expect("the table is created");
//! let store: Arc<dyn ViewStore> = Arc::new(SqlViewStore::<Sqlite>::new(pool, "saved_views"));
//! let views = SavedViews::new(store, "people", |_| Ok(Some("ada".to_owned())));
//! # let _ = views;
//! # Ok(())
//! # }
//! ```

use std::fmt;
use std::marker::PhantomData;

use antilia_widgets::crud::{MOST_LISTED, SavedView, ViewStore};
use bails::{BoxFuture, Error, ErrorKind, Result};
use sqlx::Pool;

use crate::sql::{Sql, Value};
use crate::{Dialect, checked, numbered};

/// The most characters of a panel's key and of a user's name that the table holds.
pub const MOST_KEY: usize = 255;

/// The most bytes of a view as JSON that the store keeps.
pub const MOST_VIEW_BYTES: usize = 1 << 20;

/// What sets one SQL database apart from another for [`SqlViewStore`]: the type of the column of a view as JSON.
pub trait ViewsDialect: Dialect {
    /// A text column that holds [`MOST_VIEW_BYTES`].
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

/// The statement that creates the table `table` of [`SqlViewStore`]: the panel's key, the view's id, its owner, its
/// name, whether it is shared (1) or not (0), and the view as JSON, keyed by the panel and the id.
///
/// # Panics
///
/// When `table` is not letters, digits and underscores, starting with a letter or an underscore.
pub fn saved_view_table<D: ViewsDialect>(table: &str) -> String {
    format!(
        "CREATE TABLE {} (panel VARCHAR({MOST_KEY}) NOT NULL, id VARCHAR(32) NOT NULL, \
         owned_by VARCHAR({MOST_KEY}) NOT NULL, view_name VARCHAR({MOST_KEY}) NOT NULL, is_shared BIGINT NOT NULL, \
         saved {} NOT NULL, PRIMARY KEY (panel, id))",
        checked(table),
        D::long_text()
    )
}

/// Keeps the saved views of CRUD panels in a table of the application's database, which [`saved_view_table`]
/// creates. It lists at most [`MOST_LISTED`] views of a panel, the user's first, and leaves out a row whose view it
/// cannot read.
pub struct SqlViewStore<D: Dialect> {
    pool: Pool<D::Database>,
    list_own: String,
    list_shared: String,
    find: String,
    update: String,
    insert: String,
    remove: String,
    dialect: PhantomData<D>,
}

impl<D: Dialect> fmt::Debug for SqlViewStore<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SqlViewStore")
            .field("find", &self.find)
            .finish_non_exhaustive()
    }
}

impl<D: Dialect> SqlViewStore<D> {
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
                 ORDER BY CASE WHEN owned_by = ? THEN 0 ELSE 1 END, view_name, id LIMIT {MOST_LISTED}"
            )),
            list_shared: numbered::<D>(&format!(
                "SELECT saved FROM {table} WHERE panel = ? AND is_shared = 1 ORDER BY view_name, id LIMIT {MOST_LISTED}"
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

    /// The views of the rows `sql` reads with `values`.
    async fn read(&self, sql: &str, values: Vec<Value>) -> Result<Vec<SavedView>> {
        let rows = D::Database::fetch_texts(&self.pool, sql, values)
            .await
            .map_err(|error| Error::internal("the view store cannot read views", error))?;
        Ok(rows
            .iter()
            .filter_map(|row| match serde_json::from_str(row) {
                Ok(view) => Some(view),
                Err(error) => {
                    tracing::warn!(%error, "the view store leaves out a view it cannot read");
                    None
                }
            })
            .collect())
    }

    async fn put_view(&self, view: SavedView) -> Result<()> {
        if view.panel().chars().count() > MOST_KEY || view.owner().chars().count() > MOST_KEY {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("the view store keeps panels' keys and users' names of up to {MOST_KEY} characters"),
            ));
        }
        let saved = serde_json::to_string(&view).map_err(|error| Error::internal("a view is not JSON", error))?;
        if saved.len() > MOST_VIEW_BYTES {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("the view store keeps views of up to {MOST_VIEW_BYTES} bytes as JSON"),
            ));
        }
        let values = vec![
            Value::Text(view.owner().to_owned()),
            Value::Text(view.name().to_owned()),
            Value::Int(i64::from(view.is_shared())),
            Value::Text(saved),
            Value::Text(view.panel().to_owned()),
            Value::Text(view.id().to_owned()),
        ];
        if self.update(values.clone()).await? > 0 {
            return Ok(());
        }
        match D::Database::execute(&self.pool, &self.insert, values.clone()).await {
            Ok(_) => Ok(()),
            // Another request inserted the same view first: this one is the later.
            Err(error) => match self.update(values).await? {
                0 => Err(Error::internal("the view store cannot save a view", error)),
                _ => Ok(()),
            },
        }
    }

    async fn update(&self, values: Vec<Value>) -> Result<u64> {
        D::Database::execute(&self.pool, &self.update, values)
            .await
            .map_err(|error| Error::internal("the view store cannot save a view", error))
    }
}

impl<D: Dialect> ViewStore for SqlViewStore<D> {
    fn list<'a>(&'a self, panel: &'a str, user: Option<&'a str>) -> BoxFuture<'a, Result<Vec<SavedView>>> {
        Box::pin(async move {
            match user {
                Some(user) => {
                    let values = vec![
                        Value::Text(panel.to_owned()),
                        Value::Text(user.to_owned()),
                        Value::Text(user.to_owned()),
                    ];
                    self.read(&self.list_own, values).await
                }
                None => self.read(&self.list_shared, vec![Value::Text(panel.to_owned())]).await,
            }
        })
    }

    fn find<'a>(&'a self, panel: &'a str, id: &'a str) -> BoxFuture<'a, Result<Option<SavedView>>> {
        Box::pin(async move {
            let values = vec![Value::Text(panel.to_owned()), Value::Text(id.to_owned())];
            Ok(self.read(&self.find, values).await?.into_iter().next())
        })
    }

    fn put(&self, view: SavedView) -> BoxFuture<'_, Result<()>> {
        Box::pin(self.put_view(view))
    }

    fn remove<'a>(&'a self, panel: &'a str, id: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let values = vec![Value::Text(panel.to_owned()), Value::Text(id.to_owned())];
            D::Database::execute(&self.pool, &self.remove, values)
                .await
                .map(drop)
                .map_err(|error| Error::internal("the view store cannot delete a view", error))
        })
    }
}
