//! The schema "public": its tables and its enums.

pub mod actor;
pub mod film;
pub mod film_actor;
pub mod film_list;
pub mod language;
pub mod rating_fee;

/// The enum "mpaa_rating".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, sqlx::Type)]
#[sqlx(type_name = "mpaa_rating")]
pub enum MpaaRating {
    /// "G".
    #[sqlx(rename = "G")]
    #[serde(rename = "G")]
    G,
    /// "PG".
    #[sqlx(rename = "PG")]
    #[serde(rename = "PG")]
    Pg,
    /// "PG-13".
    #[sqlx(rename = "PG-13")]
    #[serde(rename = "PG-13")]
    Pg13,
    /// "R".
    #[sqlx(rename = "R")]
    #[serde(rename = "R")]
    R,
    /// "NC-17".
    #[sqlx(rename = "NC-17")]
    #[serde(rename = "NC-17")]
    Nc17,
}

impl MpaaRating {
    /// Its values, in their order.
    pub const ALL: [Self; 5] = [Self::G, Self::Pg, Self::Pg13, Self::R, Self::Nc17];

    /// The value, as the database holds it.
    pub fn name(self) -> &'static str {
        match self {
            Self::G => "G",
            Self::Pg => "PG",
            Self::Pg13 => "PG-13",
            Self::R => "R",
            Self::Nc17 => "NC-17",
        }
    }

    /// The choices of a drop-down: none, then each value.
    pub fn choices() -> Vec<Option<Self>> {
        std::iter::once(None).chain(Self::ALL.map(Some)).collect()
    }

    /// The value of a choice of a drop-down; empty for none.
    pub fn choice_name(choice: &Option<Self>) -> String {
        choice.map(Self::name).unwrap_or_default().to_owned()
    }
}

impl std::fmt::Display for MpaaRating {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl std::str::FromStr for MpaaRating {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|value| value.name() == text)
            .ok_or_else(|| format!("{text:?} is not a value of mpaa_rating"))
    }
}
