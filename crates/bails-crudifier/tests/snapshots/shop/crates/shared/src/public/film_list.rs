//! The view "film_list": its record, and how it lists it.

use antilia_widgets::crud::ReadOnly;
use bails::Keyed;
use bails::data::InRequest;
use bails_sqlx::records::{Filtered, SqlList, Table};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the view "film_list".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FilmList {
    /// Its place in the list, which keys it.
    pub bails_place: i64,
    /// The column "film_id".
    pub film_id: Option<i32>,
    /// The column "title".
    pub title: Option<String>,
    /// The column "language".
    pub language: Option<String>,
}

impl Keyed for FilmList {
    type Key = i64;

    fn key(&self) -> i64 {
        self.bails_place
    }
}

impl FromRow<'_, PgRow> for FilmList {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            bails_place: row.try_get(bails_sqlx::records::PLACE)?,
            film_id: row.try_get("film_id")?,
            title: row.try_get("title")?,
            language: row.try_get("language")?,
        })
    }
}

/// The rows of the view, which are only listed: searched, filtered and sorted, each keyed by its place.
pub type Records = SqlList<bails_sqlx::Postgres, FilmList>;

/// The [`Records`] of the view in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("film_list")
        .searched(["title", "language"])
        .sort("film_id", "film_id")
        .sort("title", "title")
        .sort("language", "language")
        .filter("film_id", "film_id", Filtered::Number)
        .filter("title", "title", Filtered::Text)
        .filter("language", "language", Filtered::Text);
    SqlList::new(pool, table).placed_by(["film_id", "title", "language"])
}

/// The rows of the request, which the application puts into its extensions; the panel only lists them.
pub const RECORDS: ReadOnly<InRequest<Records>> = ReadOnly(InRequest::new());
