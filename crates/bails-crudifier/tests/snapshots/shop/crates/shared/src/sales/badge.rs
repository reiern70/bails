//! The table "badge": its record, and how it reads and writes it.

use bails::data::{Identifiable, InRequest};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "badge".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Badge {
    /// The column "badge_id".
    pub badge_id: Option<i32>,
    /// The column "name".
    pub name: Option<String>,
    /// The column "photo".
    pub photo: Option<i64>,
    /// The column "valid".
    pub valid: Option<String>,
}

impl Identifiable for Badge {
    type Id = i32;

    fn id(&self) -> Option<Self::Id> {
        self.badge_id
    }
}

impl FromRow<'_, PgRow> for Badge {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            badge_id: row.try_get("badge_id")?,
            name: row.try_get("name")?,
            photo: row.try_get("bails_shown_2")?,
            valid: bails_sqlx::records::cut(row.try_get("bails_shown_3")?),
        })
    }
}

impl TableRecord<sqlx::Postgres> for Badge {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(&self.name);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Badge>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("badge")
        .key("badge_id")
        .without_version()
        .columns(["name"])
        .searched(["name"])
        .sort("badge_id", "badge_id")
        .sort("name", "name")
        .shown("photo", bails_sqlx::records::ShownAs::Size, "bails_shown_2")
        .shown("valid", bails_sqlx::records::ShownAs::Text, "bails_shown_3")
        .filter("badge_id", "badge_id", Filtered::Number)
        .filter("name", "name", Filtered::Text);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

/// What names a record: its "name", as a reference to it shows it.
pub fn label(record: &Badge) -> String {
    record.name.as_deref().unwrap_or_default().trim().to_owned()
}
