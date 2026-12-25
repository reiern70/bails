//! The table "rental": its record, and how it reads and writes it.

use bails::data::{Identifiable, InRequest};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "rental".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Rental {
    /// The column "rental_id".
    pub rental_id: Option<i64>,
    /// The column "film_id".
    pub film_id: Option<bails::data::Reference<i32>>,
    /// The column "rented_at".
    pub rented_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The column "returned_at".
    pub returned_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl Identifiable for Rental {
    type Id = i64;

    fn id(&self) -> Option<Self::Id> {
        self.rental_id
    }
}

impl FromRow<'_, PgRow> for Rental {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            rental_id: row.try_get("rental_id")?,
            film_id: crate::reference(row.try_get("film_id")?, row.try_get("bails_label_1")?),
            rented_at: row.try_get("rented_at")?,
            returned_at: row.try_get("returned_at")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Rental {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(self.film_id.as_ref().map(|film_id| film_id.id))
            .add(self.rented_at)
            .add(self.returned_at);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Rental>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("rental")
        .key("rental_id")
        .without_version()
        .columns(["film_id", "rented_at", "returned_at"])
        .join(
            bails_sqlx::records::Join::new("film_id", "film", "title")
                .key("film_id")
                .read_as("bails_label_1")
                .read_when(|_| crate::access::reads("/public/film")),
        )
        .constraint(bails::data::Constraint::Reference, "rental_film_id_fkey", ["film_id"])
        .constraint(bails::data::Constraint::Check, "rental_dates", ["rented_at", "returned_at"])
        .searched([])
        .sort("rental_id", "rental_id")
        .sort("film_id", "bails_label_1")
        .sort("rented_at", "rented_at")
        .sort("returned_at", "returned_at")
        .filter("rental_id", "rental_id", Filtered::Number)
        .filter("film_id", "film_id", Filtered::Reference)
        .filter("rented_at", "rented_at", Filtered::Date)
        .filter("returned_at", "returned_at", Filtered::Date);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();
