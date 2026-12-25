//! The table "film": its record, and how it reads and writes it.

use bails::data::{Identifiable, InRequest};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "film": A film the shop rents.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Film {
    /// The column "film_id".
    pub film_id: Option<i32>,
    /// The column "title".
    pub title: Option<String>,
    /// The column "description".
    pub description: Option<String>,
    /// The column "release_year".
    pub release_year: Option<i32>,
    /// The column "language_id".
    pub language_id: Option<bails::data::Reference<i32>>,
    /// What a rental costs
    #[serde(with = "rust_decimal::serde::str_option")]
    pub rental_rate: Option<rust_decimal::Decimal>,
    /// The column "length".
    pub length: Option<i16>,
    /// The column "rating".
    pub rating: Option<crate::public::MpaaRating>,
    /// The column "special_features".
    pub special_features: Option<String>,
    /// The column "title_length".
    pub title_length: Option<i32>,
}

impl Identifiable for Film {
    type Id = i32;

    fn id(&self) -> Option<Self::Id> {
        self.film_id
    }
}

impl FromRow<'_, PgRow> for Film {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            film_id: row.try_get("film_id")?,
            title: row.try_get("title")?,
            description: row.try_get("description")?,
            release_year: row.try_get("release_year")?,
            language_id: crate::reference(row.try_get("language_id")?, row.try_get("bails_label_4")?),
            rental_rate: row.try_get("rental_rate")?,
            length: row.try_get("length")?,
            rating: row.try_get("rating")?,
            special_features: bails_sqlx::records::cut(row.try_get("bails_shown_8")?),
            title_length: row.try_get("title_length")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Film {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(&self.title)
            .add(&self.description)
            .add(self.release_year)
            .add(self.language_id.as_ref().map(|language_id| language_id.id))
            .add(self.rental_rate)
            .add(self.length)
            .add(self.rating);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Film>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("film")
        .key("film_id")
        .without_version()
        .columns(["title", "description", "release_year", "language_id", "rental_rate", "length", "rating"])
        .join(
            bails_sqlx::records::Join::new("language_id", "language", "name")
                .key("language_id")
                .read_as("bails_label_4")
                .read_when(|_| crate::access::reads("/public/language")),
        )
        .constraint(bails::data::Constraint::Reference, "film_language_id_fkey", ["language_id"])
        .constraint(bails::data::Constraint::Check, "film_free", ["title", "rental_rate"])
        .constraint(bails::data::Constraint::Check, "film_length_check", ["length"])
        .constraint(bails::data::Constraint::Check, "film_rental_rate_check", ["rental_rate"])
        .searched(["title", "description"])
        .sort("film_id", "film_id")
        .sort("title", "title")
        .sort("description", "description")
        .sort("release_year", "release_year")
        .sort("language_id", "bails_label_4")
        .sort("rental_rate", "rental_rate")
        .sort("length", "length")
        .sort("rating", "rating")
        .shown("special_features", bails_sqlx::records::ShownAs::Text, "bails_shown_8")
        .sort("title_length", "title_length")
        .filter("film_id", "film_id", Filtered::Number)
        .filter("title", "title", Filtered::Text)
        .filter("description", "description", Filtered::Text)
        .filter("release_year", "release_year", Filtered::Number)
        .filter("language_id", "language_id", Filtered::Reference)
        .filter("rental_rate", "rental_rate", Filtered::Number)
        .filter("length", "length", Filtered::Number)
        .filter("rating", "rating", Filtered::Values)
        .filter("title_length", "title_length", Filtered::Number);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

/// What names a record: its "title", as a reference to it shows it.
pub fn label(record: &Film) -> String {
    record.title.as_deref().unwrap_or_default().trim().to_owned()
}
