//! The table "actor": its record, and how it reads and writes it.

use bails::data::{Identifiable, InRequest};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "actor".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Actor {
    /// The column "actor_id".
    pub actor_id: Option<i32>,
    /// The column "first_name".
    pub first_name: Option<String>,
    /// The column "last_name".
    pub last_name: Option<String>,
    /// The column "email".
    pub email: Option<String>,
}

impl Identifiable for Actor {
    type Id = i32;

    fn id(&self) -> Option<Self::Id> {
        self.actor_id
    }
}

impl FromRow<'_, PgRow> for Actor {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            actor_id: row.try_get("actor_id")?,
            first_name: row.try_get("first_name")?,
            last_name: row.try_get("last_name")?,
            email: row.try_get_unchecked("email")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Actor {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(&self.first_name)
            .add(&self.last_name)
            .add(&self.email);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Actor>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("actor")
        .key("actor_id")
        .without_version()
        .columns(["first_name", "last_name", "email"])
        .constraint(bails::data::Constraint::Unique, "actor_email_idx", ["email"])
        .constraint(bails::data::Constraint::Unique, "actor_name_key", ["last_name", "first_name"])
        .searched(["first_name", "last_name", "email"])
        .sort("actor_id", "actor_id")
        .sort("first_name", "first_name")
        .sort("last_name", "last_name")
        .sort("email", "email")
        .filter("actor_id", "actor_id", Filtered::Number)
        .filter("first_name", "first_name", Filtered::Text)
        .filter("last_name", "last_name", Filtered::Text)
        .filter("email", "email", Filtered::Text);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

/// What names a record: its "first_name", as a reference to it shows it.
pub fn label(record: &Actor) -> String {
    record.first_name.as_deref().unwrap_or_default().trim().to_owned()
}
