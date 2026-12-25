//! The table "refund": its record, and how it reads and writes it.

use bails::data::{Identifiable, InRequest};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "refund".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Refund {
    /// The column "refund_id".
    pub refund_id: Option<i32>,
    /// The column "payment_paid_at".
    pub payment_paid_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The column "payment_id".
    pub payment_id: Option<i32>,
}

impl Identifiable for Refund {
    type Id = i32;

    fn id(&self) -> Option<Self::Id> {
        self.refund_id
    }
}

impl FromRow<'_, PgRow> for Refund {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            refund_id: row.try_get("refund_id")?,
            payment_paid_at: row.try_get("payment_paid_at")?,
            payment_id: row.try_get("payment_id")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Refund {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(self.payment_paid_at)
            .add(self.payment_id);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Refund>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("refund")
        .key("refund_id")
        .without_version()
        .columns(["payment_paid_at", "payment_id"])
        .constraint(bails::data::Constraint::Reference, "refund_payment_paid_at_payment_id_fkey", ["payment_paid_at", "payment_id"])
        .searched([])
        .sort("refund_id", "refund_id")
        .sort("payment_paid_at", "payment_paid_at")
        .sort("payment_id", "payment_id")
        .filter("refund_id", "refund_id", Filtered::Number)
        .filter("payment_paid_at", "payment_paid_at", Filtered::Date)
        .filter("payment_id", "payment_id", Filtered::Number);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();
