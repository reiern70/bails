//! The table "rating_fee": its record, and how it reads and writes it.

use bails::data::{Identifiable, InRequest};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "rating_fee".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RatingFee {
    /// The column "rating".
    pub rating: Option<crate::public::MpaaRating>,
    /// The column "fee".
    #[serde(with = "rust_decimal::serde::str_option")]
    pub fee: Option<rust_decimal::Decimal>,
}

impl Identifiable for RatingFee {
    type Id = bails_sqlx::records::SingleKey<crate::public::MpaaRating>;

    fn id(&self) -> Option<Self::Id> {
        self.rating.map(bails_sqlx::records::SingleKey)
    }
}

impl FromRow<'_, PgRow> for RatingFee {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            rating: row.try_get("rating")?,
            fee: row.try_get("fee")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for RatingFee {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(self.fee);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, RatingFee>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("rating_fee")
        .written_key(["rating"])
        .without_version()
        .columns(["fee"])
        .constraint(bails::data::Constraint::Unique, "rating_fee_pkey", ["rating"])
        .searched([])
        .sort("rating", "rating")
        .sort("fee", "fee")
        .filter("rating", "rating", Filtered::Values)
        .filter("fee", "fee", Filtered::Number);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();
