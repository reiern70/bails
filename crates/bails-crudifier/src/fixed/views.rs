//! The views users save of the tables' lists: a search, filters, a sort and columns under a name, each its user's or
//! shared with whoever may read the table, in a table of the application's own.

use std::sync::Arc;

use antilia_widgets::crud::{SavedViews, SqlViewStore, ViewStore};
use bails::PageContext;
use bails_sqlx::views::create_saved_views;
use sqlx::postgres::PgPool;

use crate::access;

/// The table of the views, in the first schema of the application's.
pub const TABLE: &str = "bails_view";

/// Where the views are kept: the application keeps it in its extensions.
#[derive(Clone)]
pub struct Views(Arc<dyn ViewStore>);

impl Views {
    /// The views in the database of `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self(Arc::new(SqlViewStore::<bails_sqlx::Postgres>::new(pool, TABLE)))
    }
}

/// Creates the table of the views in the database of `pool`, unless it is there; only then does the user of the database
/// need the right to create tables.
///
/// # Errors
///
/// When the table is not there and the database refuses to create it, or does not answer.
pub async fn create(pool: &PgPool) -> bails::Result<()> {
    create_saved_views::<bails_sqlx::Postgres>(pool, TABLE).await
}

/// The views of the list at `route`, of rows of `table`, for the user of the request being answered: saved, opened
/// and deleted only with the right to read the table. A view opened shows the rows and the columns its reader may
/// see, for it holds how they are listed and none of them.
///
/// # Panics
///
/// When no request is being answered, or the application was built without its [`Views`].
pub fn of(route: &'static str, table: &'static str) -> SavedViews {
    let request = bails::current::request().expect("a page is built for a request");
    let Views(store) = request.extension::<Views>().expect("the application has its views").clone();
    SavedViews::new(store, route, move |cx: &PageContext<'_>| {
        if access::may_read(table) { access::who(cx) } else { Ok(None) }
    })
}
