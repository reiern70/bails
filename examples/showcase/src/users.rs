//! The users of the grids.

use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use antilia_widgets::table::{ExportValue, Footer};
use bails::data::{
    CrudProvider, DataProvider, Identifiable, Query, Refusal, Saved, Sort, SortOrder, Versioned, Written,
};
use bails::{Args, Error, ErrorKind, PageContext, Result};
use chrono::{DateTime, Datelike, NaiveDate};
use serde_json::{Value, json};

use crate::frame::{text, text_with};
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

const STREETS: [&str; 10] = [
    "Linden Street",
    "Harbour Road",
    "Mill Lane",
    "Church Street",
    "Station Road",
    "Park Avenue",
    "High Street",
    "River Walk",
    "Garden Row",
    "Market Square",
];

/// How many users there are.
pub const COUNT: u32 = 1000;

/// How many users the grids hold at most, those added included.
pub const MOST: usize = 2000;

/// The longest text of a user's field.
pub const MAX_LENGTH: usize = 60;

/// The longest address of a user.
pub const ADDRESS_MAX_LENGTH: usize = 120;

/// The countries a user may have, by name, after the empty choice of a user who has none yet, which `country` tells.
pub fn countries(country: &str) -> Vec<String> {
    country
        .is_empty()
        .then(String::new)
        .into_iter()
        .chain(
            names::by_name(names::COUNTRIES, names::country)
                .into_iter()
                .map(str::to_owned),
        )
        .collect()
}

/// The name of the country `code`, or what the empty choice asks for.
pub fn country_label(code: &str) -> String {
    if code.is_empty() {
        text("grid-choose-one")
    } else {
        names::country(code)
    }
}

/// A user.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub id: u32,
    pub first_name: String,
    pub last_name: String,
    pub city: String,
    pub country: String,
    #[serde(default)]
    pub country_name: String,
    #[serde(default)]
    pub born: Option<NaiveDate>,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub home_phone: String,
    #[serde(default)]
    pub cell_phone: String,
    /// How far the user got, from 0 to 100, which the JSON grid shows as a bar and advances as it pushes (#413).
    #[serde(default)]
    pub progress: u8,
}

impl User {
    /// The field of the user whose text is too long: an address longer than [`ADDRESS_MAX_LENGTH`], another longer than
    /// [`MAX_LENGTH`].
    pub fn too_long(&self) -> Option<&'static str> {
        [
            ("first_name", &self.first_name),
            ("last_name", &self.last_name),
            ("city", &self.city),
            ("address", &self.address),
            ("home_phone", &self.home_phone),
            ("cell_phone", &self.cell_phone),
        ]
        .into_iter()
        .find(|(field, text)| {
            let most = if *field == "address" {
                ADDRESS_MAX_LENGTH
            } else {
                MAX_LENGTH
            };
            text.chars().count() > most
        })
        .map(|(field, _)| field)
    }

    /// The user's age on `day`.
    pub fn age(&self, day: NaiveDate) -> Option<u32> {
        self.born.and_then(|born| day.years_since(born))
    }

    /// The user as a jCard (RFC 7095), the JSON form of a vCard.
    pub fn jcard(&self) -> Value {
        let mut properties = vec![
            json!(["version", {}, "text", "4.0"]),
            json!(["fn", {}, "text", format!("{} {}", self.first_name, self.last_name)]),
            json!(["n", {}, "text", [self.last_name, self.first_name, "", "", ""]]),
        ];
        if let Some(born) = self.born {
            properties.push(json!(["bday", {}, "date", born.to_string()]));
        }
        for (kind, phone) in [("home", &self.home_phone), ("cell", &self.cell_phone)] {
            if !phone.is_empty() {
                properties.push(json!(["tel", {"type": [kind, "voice"]}, "uri", format!("tel:{phone}")]));
            }
        }
        properties.push(json!([
            "adr",
            {},
            "text",
            ["", "", self.address, self.city, "", "", self.country_name]
        ]));
        json!(["vcard", properties])
    }

    fn with_details(self) -> Self {
        let id = self.id;
        let spread = |prime: u32, count: u32| (id.wrapping_mul(prime) ^ (id >> 3)) % count;
        let born = NaiveDate::from_ymd_opt(
            1950 + i32::try_from(spread(7919, 56)).unwrap_or_default(),
            1 + spread(104_729, 12),
            1 + spread(1_299_709, 28),
        );
        let street = STREETS[usize::try_from(spread(31, 10)).unwrap_or_default()];
        Self {
            born,
            address: format!("{} {street}", 1 + spread(613, 180)),
            home_phone: format!("{:03}-555-{:04}", 200 + spread(431, 800), spread(9973, 10_000)),
            cell_phone: format!("{:03}-555-{:04}", 200 + spread(577, 800), spread(7907, 10_000)),
            progress: 0,
            ..self
        }
    }
}

impl Identifiable for User {
    type Id = u32;

    fn id(&self) -> Option<u32> {
        (self.id != 0).then_some(self.id)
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
                ..User::default()
            }
            .with_details()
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

/// Whether `user`'s first or last name holds `filter`, lower case and trimmed.
fn named_as(user: &User, filter: &str) -> bool {
    user.first_name.to_lowercase().contains(filter) || user.last_name.to_lowercase().contains(filter)
}

/// The users of the grids, which they create, edit and delete: the same thousand at every start, shared by every
/// visitor as Advanced Widgets' demo shares its database, at most [`MOST`]. Each with its version, which each write
/// changes.
#[derive(Clone)]
pub struct UserRecords(Arc<Mutex<Store>>);

struct Store {
    last: u32,
    held: Vec<Versioned<User>>,
}

static RECORDS: LazyLock<UserRecords> = LazyLock::new(|| {
    UserRecords(Arc::new(Mutex::new(Store {
        last: COUNT,
        held: USERS
            .iter()
            .cloned()
            .map(|record| Versioned { record, version: 1 })
            .collect(),
    })))
});

impl UserRecords {
    /// The users of the grids.
    pub fn shared() -> UserRecords {
        RECORDS.clone()
    }

    fn store(&self) -> MutexGuard<'_, Store> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the grids hold as many users as they may.
    pub fn full(&self) -> bool {
        self.store().held.len() >= MOST
    }

    /// The users whose name holds `filter`, in `sort`'s order, by first name else.
    pub fn found(&self, filter: &str, sort: Option<&Sort>) -> Vec<User> {
        let filter = filter.trim().to_lowercase();
        let mut found: Vec<User> = self
            .store()
            .held
            .iter()
            .filter(|versioned| named_as(&versioned.record, &filter))
            .map(|versioned| versioned.record.clone())
            .collect();
        match sort.map(|sort| sort.key.as_str()) {
            Some("last_name") => found.sort_by_key(|user| (user.last_name.to_lowercase(), user.id)),
            Some("born") => found.sort_by_key(|user| (user.born, user.id)),
            Some("id") => found.sort_by_key(|user| user.id),
            _ => found.sort_by_key(|user| (user.first_name.to_lowercase(), user.id)),
        }
        if sort.is_some_and(|sort| sort.order == SortOrder::Descending) {
            found.reverse();
        }
        found
    }

    /// The user `id`, with the name of their country and their version.
    pub fn read(&self, id: u32) -> Option<Versioned<User>> {
        self.store()
            .held
            .iter()
            .find(|versioned| versioned.record.id == id)
            .map(|versioned| Versioned {
                record: named(versioned.record.clone()),
                version: versioned.version,
            })
    }

    /// Adds `user` with a key of its own; `None` when the grids are full or a text is too long.
    pub fn add(&self, user: &User) -> Option<u32> {
        let mut store = self.store();
        if store.held.len() >= MOST || user.too_long().is_some() {
            return None;
        }
        store.last += 1;
        let id = store.last;
        store.held.push(Versioned {
            record: User {
                id,
                country_name: String::new(),
                ..user.clone()
            },
            version: 1,
        });
        Some(id)
    }

    /// Writes `user` over the user `id` at `version`.
    pub fn update(&self, id: u32, version: u64, user: &User) -> Written {
        let mut store = self.store();
        let Some(held) = store.held.iter_mut().find(|versioned| versioned.record.id == id) else {
            return Written::Gone;
        };
        if held.version != version || user.too_long().is_some() {
            return Written::Changed;
        }
        held.record = User {
            id,
            country_name: String::new(),
            progress: held.record.progress,
            ..user.clone()
        };
        held.version += 1;
        Written::Done
    }

    /// Advances the progress of the user `id` by `by`, back to 0 past 100, as Advanced Widgets' demo does, without a new
    /// version: an edit under way is no conflict with it. `false` when the user is gone.
    pub fn advance(&self, id: u32, by: u8) -> bool {
        let mut store = self.store();
        let Some(held) = store.held.iter_mut().find(|versioned| versioned.record.id == id) else {
            return false;
        };
        let progress = held.record.progress.saturating_add(by);
        held.record.progress = if progress > 100 { 0 } else { progress };
        true
    }

    /// Deletes the user `id` at `version`.
    pub fn remove(&self, id: u32, version: u64) -> Written {
        let mut store = self.store();
        match store.held.iter().position(|versioned| versioned.record.id == id) {
            None => Written::Gone,
            Some(at) if store.held[at].version != version => Written::Changed,
            Some(at) => {
                store.held.remove(at);
                Written::Done
            }
        }
    }

    /// The users whose name holds `filter`.
    fn kept(&self, filter: &str) -> Vec<User> {
        let filter = filter.trim().to_lowercase();
        self.store()
            .held
            .iter()
            .filter(|versioned| named_as(&versioned.record, &filter))
            .map(|versioned| versioned.record.clone())
            .collect()
    }
}

impl DataProvider for UserRecords {
    type Row = User;
    type Filter = String;

    async fn count(&self, filter: &String, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(self.kept(filter).len() as u64)
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<User>> {
        let found = self.found(query.filter, query.sort);
        Ok(query.slice(&found).iter().cloned().map(named).collect())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<User>> {
        Ok(self.read(*id).map(|versioned| versioned.record))
    }
}

impl CrudProvider for UserRecords {
    async fn find(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<Versioned<User>>> {
        Ok(self.read(*id))
    }

    async fn save(&self, user: &User, version: Option<u64>, _cx: &PageContext<'_>) -> Result<Saved<u32>> {
        match (user.id(), version) {
            (None, _) => self
                .add(user)
                .map(Saved::Inserted)
                .ok_or_else(|| Error::new(ErrorKind::TooLarge, "the grids hold no more users")),
            (Some(id), Some(version)) => Ok(match self.update(id, version, user) {
                Written::Done => Saved::Updated,
                Written::Changed | Written::Gone => Saved::Stale,
                Written::Refused => Saved::Refused(Refusal::default()),
            }),
            (Some(_), None) => Ok(Saved::Stale),
        }
    }

    async fn delete(&self, id: &u32, version: u64, _cx: &PageContext<'_>) -> Result<Written> {
        Ok(self.remove(*id, version))
    }
}

/// `date` as a cell of an export.
pub fn exported_day(date: NaiveDate) -> ExportValue {
    ExportValue::Date {
        year: date.year(),
        month: u8::try_from(date.month()).unwrap_or(1),
        day: u8::try_from(date.day()).unwrap_or(1),
    }
}

/// The footer of the grids: how many users the filter keeps and their average age.
pub struct UsersFooter;

impl Footer<String> for UsersFooter {
    async fn footer(&self, filter: &String, count: u64, _cx: &PageContext<'_>) -> Result<Value> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let today = DateTime::from_timestamp(i64::try_from(now).unwrap_or_default(), 0)
            .unwrap_or_default()
            .date_naive();
        let ages: Vec<u32> = RECORDS.kept(filter).iter().filter_map(|user| user.age(today)).collect();
        let average = if ages.is_empty() {
            0
        } else {
            ages.iter().map(|age| u64::from(*age)).sum::<u64>() / ages.len() as u64
        };
        Ok(json!({
            "users": text_with("grid-footer-users", &Args::new().with("count", count)),
            "age": text_with("grid-footer-age", &Args::new().with("age", average)),
        }))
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
