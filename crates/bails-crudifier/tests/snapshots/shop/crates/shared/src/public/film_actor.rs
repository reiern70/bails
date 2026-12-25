//! The table "film_actor": its record, and how it reads and writes it.

use bails::data::{Identifiable, InRequest};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "film_actor".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FilmActor {
    /// The column "actor_id".
    pub actor_id: Option<i32>,
    /// The column "film_id".
    pub film_id: Option<i32>,
}

impl Identifiable for FilmActor {
    type Id = bails_sqlx::records::CompositeKey<(i32, i32)>;

    fn id(&self) -> Option<Self::Id> {
        Some(bails_sqlx::records::CompositeKey((self.actor_id?, self.film_id?)))
    }
}

impl FromRow<'_, PgRow> for FilmActor {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            actor_id: row.try_get("actor_id")?,
            film_id: row.try_get("film_id")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for FilmActor {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        let _ = values;
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, FilmActor>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("film_actor")
        .written_key(["actor_id", "film_id"])
        .without_version()
        .columns([])
        .constraint(bails::data::Constraint::Unique, "film_actor_pkey", ["actor_id", "film_id"])
        .constraint(bails::data::Constraint::Reference, "film_actor_actor_id_fkey", ["actor_id"])
        .constraint(bails::data::Constraint::Reference, "film_actor_film_id_fkey", ["film_id"])
        .searched([])
        .sort("actor_id", "actor_id")
        .sort("film_id", "film_id")
        .filter("actor_id", "actor_id", Filtered::Number)
        .filter("film_id", "film_id", Filtered::Number);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();
