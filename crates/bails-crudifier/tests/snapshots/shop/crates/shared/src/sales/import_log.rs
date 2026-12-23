//! The table "import_log": its record, and how it lists it.

use antilia_widgets::crud::ReadOnly;
use bails::Keyed;
use bails::data::InRequest;
use bails_sqlx::records::{Filtered, SqlList, Table};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "import_log".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ImportLog {
    /// Its place in the list, which keys it.
    pub bails_place: i64,
    /// The column "line".
    pub line: Option<String>,
    /// The column "read_at".
    pub read_at: Option<chrono::NaiveDateTime>,
}

impl Keyed for ImportLog {
    type Key = i64;

    fn key(&self) -> i64 {
        self.bails_place
    }
}

impl FromRow<'_, PgRow> for ImportLog {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            bails_place: row.try_get(bails_sqlx::records::PLACE)?,
            line: row.try_get("line")?,
            read_at: row.try_get("read_at")?,
        })
    }
}

/// The rows of the table, which are only listed: searched, filtered and sorted, each keyed by its place.
pub type Records = SqlList<bails_sqlx::Postgres, ImportLog>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("import_log")
        .searched(["line"])
        .sort("line", "line")
        .sort("read_at", "read_at")
        .filter("line", "line", Filtered::Text)
        .filter("read_at", "read_at", Filtered::Date);
    SqlList::new(pool, table).placed_by(["line", "read_at"])
}

/// The rows of the request, which the application puts into its extensions; the panel only lists them.
pub const RECORDS: ReadOnly<InRequest<Records>> = ReadOnly(InRequest::new());
