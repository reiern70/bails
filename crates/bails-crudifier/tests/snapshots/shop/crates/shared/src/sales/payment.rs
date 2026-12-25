//! The table "payment": its record, and how it reads and writes it.

use bails::data::{Identifiable, InRequest};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "payment".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Payment {
    /// The column "payment_id".
    pub payment_id: Option<i32>,
    /// The column "rental_id".
    pub rental_id: Option<i64>,
    /// The column "amount".
    #[serde(with = "rust_decimal::serde::str_option")]
    pub amount: Option<rust_decimal::Decimal>,
    /// The column "paid_at".
    pub paid_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl Identifiable for Payment {
    type Id = bails_sqlx::records::CompositeKey<(chrono::DateTime<chrono::Utc>, i32)>;

    fn id(&self) -> Option<Self::Id> {
        Some(bails_sqlx::records::CompositeKey((self.paid_at?, self.payment_id?)))
    }
}

impl FromRow<'_, PgRow> for Payment {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            payment_id: row.try_get("payment_id")?,
            rental_id: row.try_get("rental_id")?,
            amount: row.try_get("amount")?,
            paid_at: row.try_get("paid_at")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Payment {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(self.rental_id)
            .add(self.amount);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Payment>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("payment")
        .written_key(["paid_at", "payment_id"])
        .without_version()
        .columns(["rental_id", "amount"])
        .constraint(bails::data::Constraint::Reference, "payment_rental_id_fkey", ["rental_id"])
        .searched([])
        .sort("payment_id", "payment_id")
        .sort("rental_id", "rental_id")
        .sort("amount", "amount")
        .sort("paid_at", "paid_at")
        .filter("payment_id", "payment_id", Filtered::Number)
        .filter("rental_id", "rental_id", Filtered::Number)
        .filter("amount", "amount", Filtered::Number)
        .filter("paid_at", "paid_at", Filtered::Date);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();
