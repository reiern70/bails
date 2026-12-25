//! The table "Note": its record, and how it reads and writes it.

use bails::data::{Identifiable, InRequest};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "Note".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Note {
    /// The column "id".
    pub id: Option<i32>,
    /// The column "Text".
    pub text: Option<String>,
    /// The column "order".
    pub order: Option<i32>,
    /// The column "reference".
    pub reference: Option<uuid::Uuid>,
    /// The column "data".
    #[serde(with = "crate::json_text")]
    pub data: Option<serde_json::Value>,
}

impl Identifiable for Note {
    type Id = i32;

    fn id(&self) -> Option<Self::Id> {
        self.id
    }
}

impl FromRow<'_, PgRow> for Note {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            text: row.try_get("Text")?,
            order: row.try_get("order")?,
            reference: row.try_get("reference")?,
            data: row.try_get("data")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Note {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(&self.text)
            .add(self.order)
            .add(self.reference)
            .add(&self.data);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Note>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("\"Note\"")
        .key("id")
        .without_version()
        .columns(["\"Text\"", "\"order\"", "reference", "data"])
        .field("\"Text\"", "text")
        .searched(["\"Text\""])
        .sort("id", "id")
        .sort("text", "\"Text\"")
        .sort("order", "\"order\"")
        .sort("reference", "reference")
        .filter("id", "id", Filtered::Number)
        .filter("text", "\"Text\"", Filtered::Text)
        .filter("order", "\"order\"", Filtered::Number);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

/// What names a record: its "Text", as a reference to it shows it.
pub fn label(record: &Note) -> String {
    record.text.as_deref().unwrap_or_default().trim().to_owned()
}
