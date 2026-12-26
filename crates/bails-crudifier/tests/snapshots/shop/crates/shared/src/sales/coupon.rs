//! The table "coupon": its record, and how it reads and writes it.

use bails::data::{Identifiable, InRequest};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "coupon".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Coupon {
    /// The column "coupon_id".
    pub coupon_id: Option<uuid::Uuid>,
    /// The column "percent".
    pub percent: Option<i16>,
    /// The column "access_token".
    ///
    /// A secret: written, but never read nor sent; `None` leaves it as it is.
    #[serde(skip)]
    pub access_token: Option<String>,
    /// The column "kind".
    pub kind: Option<String>,
}

impl Identifiable for Coupon {
    type Id = uuid::Uuid;

    fn id(&self) -> Option<Self::Id> {
        self.coupon_id
    }
}

impl FromRow<'_, PgRow> for Coupon {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            coupon_id: row.try_get("coupon_id")?,
            percent: row.try_get("percent")?,
            access_token: None,
            kind: row.try_get("kind")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Coupon {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(self.percent)
            .add_unless(self.access_token.is_none(), &self.access_token)
            .add(&self.kind);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Coupon>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("coupon")
        .written_key(["coupon_id"])
        .without_version()
        .columns(["percent", "access_token", "kind"])
        .unlogged(["access_token"])
        .constraint(bails::data::Constraint::Unique, "coupon_pkey", ["coupon_id"])
        .constraint(bails::data::Constraint::Check, "coupon_kind_check", ["kind"])
        .constraint(bails::data::Constraint::Check, "coupon_percent_check", ["percent"])
        .searched(["kind"])
        .sort("coupon_id", "coupon_id")
        .sort("percent", "percent")
        .sort("kind", "kind")
        .filter("percent", "percent", Filtered::Number)
        .filter("kind", "kind", Filtered::Text);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

/// What names a record: its "kind", as a reference to it shows it.
pub fn label(record: &Coupon) -> String {
    record.kind.as_deref().unwrap_or_default().trim().to_owned()
}
