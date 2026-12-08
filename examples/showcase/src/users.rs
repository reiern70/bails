//! The users of the grids.

use std::sync::LazyLock;

use bails::data::{DataProvider, Query, Sort, SortOrder};
use bails::{Keyed, PageContext, Result};

use crate::names;
use serde::{Deserialize, Serialize};

const FIRST_NAMES: [&str; 26] = [
    "Alba", "Bruno", "Carla", "Dario", "Elena", "Felix", "Greta", "Hugo", "Ines", "Jonas", "Karin", "Lucas", "Marta",
    "Nils", "Olga", "Pablo", "Quinn", "Rosa", "Sven", "Tania", "Ugo", "Vera", "Walter", "Ximena", "Yusuf", "Zoe",
];

const LAST_NAMES: [&str; 25] = [
    "Alvarez",
    "Becker",
    "Costa",
    "Dumont",
    "Eriksen",
    "Fontana",
    "Garcia",
    "Hoffmann",
    "Ivanova",
    "Jansen",
    "Kowalski",
    "Lindqvist",
    "Moreau",
    "Novak",
    "Okafor",
    "Petrov",
    "Quintero",
    "Rossi",
    "Schmidt",
    "Tanaka",
    "Ueda",
    "Vargas",
    "Weber",
    "Yilmaz",
    "Zimmermann",
];

const CITIES: [(&str, &str); 12] = [
    ("AR", "Rosario"),
    ("BR", "Curitiba"),
    ("CA", "Halifax"),
    ("DE", "Leipzig"),
    ("ES", "Bilbao"),
    ("FR", "Nantes"),
    ("GB", "Bristol"),
    ("IT", "Bologna"),
    ("JP", "Sendai"),
    ("NO", "Bergen"),
    ("US", "Austin"),
    ("UY", "Salto"),
];

/// How many users there are.
pub const COUNT: u32 = 1000;

/// A user.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub id: u32,
    pub first_name: String,
    pub last_name: String,
    pub city: String,
    pub country: String,
    #[serde(default)]
    pub country_name: String,
}

impl Keyed for User {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

/// The users, the same at every start.
static USERS: LazyLock<Vec<User>> = LazyLock::new(|| {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut pick = |count: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % count as u64).unwrap_or_default()
    };
    (1..=COUNT)
        .map(|id| {
            let first_name = FIRST_NAMES[pick(FIRST_NAMES.len())].to_owned();
            let last_name = LAST_NAMES[pick(LAST_NAMES.len())].to_owned();
            let (country, city) = CITIES[pick(CITIES.len())];
            User {
                id,
                first_name,
                last_name,
                city: city.to_owned(),
                country: country.to_owned(),
                country_name: String::new(),
            }
        })
        .collect()
});

/// The users whose first or last name holds `filter`, whatever its case.
pub fn found(filter: &str) -> Vec<User> {
    let filter = filter.trim().to_lowercase();
    USERS
        .iter()
        .filter(|user| {
            user.first_name.to_lowercase().contains(&filter) || user.last_name.to_lowercase().contains(&filter)
        })
        .cloned()
        .collect()
}

/// The users of a grid, filtered by name and sorted by first or last name.
pub struct Users;

impl DataProvider for Users {
    type Row = User;
    type Filter = String;

    async fn count(&self, filter: &String, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(found(filter).len() as u64)
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<User>> {
        let mut rows = found(query.filter);
        let key = query.sort.map_or("first_name", |Sort { key, .. }| key.as_str());
        let name = |user: &User| match key {
            "last_name" => (user.last_name.clone(), user.id),
            _ => (user.first_name.clone(), user.id),
        };
        rows.sort_by_key(name);
        if query
            .sort
            .is_some_and(|Sort { order, .. }| *order == SortOrder::Descending)
        {
            rows.reverse();
        }
        Ok(query.slice(&rows).iter().cloned().map(named).collect())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<User>> {
        Ok(user(*id))
    }
}

/// The user `id`, with the name of their country.
pub fn user(id: u32) -> Option<User> {
    USERS.iter().find(|user| user.id == id).cloned().map(named)
}

/// `user` with the name of its country, in the request's language.
fn named(user: User) -> User {
    User {
        country_name: names::country(&user.country),
        ..user
    }
}
