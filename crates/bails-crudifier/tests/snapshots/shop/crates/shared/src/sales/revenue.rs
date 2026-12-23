//! The view "revenue": its record, and how it lists it.

use antilia_widgets::crud::ReadOnly;
use bails::Keyed;
use bails::data::InRequest;
use bails_sqlx::records::{Filtered, SqlList, Table};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the view "revenue".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Revenue {
    /// Its place in the list, which keys it.
    pub bails_place: i64,
    /// The column "month".
    pub month: Option<chrono::DateTime<chrono::Utc>>,
    /// The column "total".
    #[serde(with = "rust_decimal::serde::str_option")]
    pub total: Option<rust_decimal::Decimal>,
}

impl Keyed for Revenue {
    type Key = i64;

    fn key(&self) -> i64 {
        self.bails_place
    }
}

impl FromRow<'_, PgRow> for Revenue {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            bails_place: row.try_get(bails_sqlx::records::PLACE)?,
            month: row.try_get("month")?,
            total: row.try_get("total")?,
        })
    }
}

/// The rows of the view, which are only listed: searched, filtered and sorted, each keyed by its place.
pub type Records = SqlList<bails_sqlx::Postgres, Revenue>;

/// The [`Records`] of the view in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("revenue")
        .searched([])
        .sort("month", "month")
        .sort("total", "total")
        .filter("month", "month", Filtered::Date)
        .filter("total", "total", Filtered::Number);
    SqlList::new(pool, table).placed_by(["month", "total"])
}

/// The rows of the request, which the application puts into its extensions; the panel only lists them.
pub const RECORDS: ReadOnly<InRequest<Records>> = ReadOnly(InRequest::new());
