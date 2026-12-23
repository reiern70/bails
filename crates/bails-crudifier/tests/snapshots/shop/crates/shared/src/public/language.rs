//! The table "language": its record, and how it reads and writes it.

use bails::data::{Identifiable, InRequest};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "language".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Language {
    /// The column "language_id".
    pub language_id: Option<i32>,
    /// The column "name".
    pub name: Option<String>,
    /// The column "last_update".
    pub last_update: Option<chrono::DateTime<chrono::Utc>>,
}

impl Identifiable for Language {
    type Id = i32;

    fn id(&self) -> Option<Self::Id> {
        self.language_id
    }
}

impl FromRow<'_, PgRow> for Language {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            language_id: row.try_get("language_id")?,
            name: row.try_get("name")?,
            last_update: row.try_get("last_update")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Language {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(&self.name)
            .add(self.last_update);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Language>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("language")
        .key("language_id")
        .without_version()
        .columns(["name", "last_update"])
        .searched(["name"])
        .sort("language_id", "language_id")
        .sort("name", "name")
        .sort("last_update", "last_update")
        .filter("language_id", "language_id", Filtered::Number)
        .filter("name", "name", Filtered::Text)
        .filter("last_update", "last_update", Filtered::Date);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

/// What names a record: its "name", as a reference to it shows it.
pub fn label(record: &Language) -> String {
    record.name.as_deref().unwrap_or_default().trim().to_owned()
}
