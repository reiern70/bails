//! What the pages of the application share: the records of all tables, how they are read and written, the layout,
//! the access, the audit log, and the pages of no table.

pub mod access;
pub mod audit;
pub mod home;
pub mod layout;
pub mod pages;
pub mod shown;
pub mod sign_in;
pub mod views;
pub mod public;
pub mod sales;

/// The longest key as text that a page's address opens a record by.
pub const MAX_KEY: usize = 256;

/// The reference of a column to the row whose key it holds, labelled as that row's label reads, or by the key when it
/// has none or the user may not read that row's table; none when the column is empty.
pub fn reference<K: std::fmt::Display>(key: Option<K>, label: Option<String>) -> Option<bails::data::Reference<K>> {
    key.map(|key| {
        let label = label.map_or_else(|| key.to_string(), |label| label.trim().to_owned());
        bails::data::Reference::new(key, label)
    })
}

/// `app` with the pages of no table, and what they and the lists keep in the database of `pool`.
pub fn mount(app: bails::AppBuilder, pool: &sqlx::PgPool) -> bails::AppBuilder {
    app.mount::<home::Page>("/")
        .mount::<sign_in::Page>("/sign-in")
        .mount::<audit::Page>("/audit")
        .extension(audit::records(pool.clone()))
        .extension(views::Views::new(pool.clone()))
}

/// The session's data: the user signed in and their role; their time zone, the clock the moments are written on, by its
/// IANA name; and the style they chose, by its name.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Visit {
    pub user: Option<String>,
    pub role: Option<String>,
    pub zone: Option<String>,
    pub theme: Option<String>,
}

/// The time zone the user chose on the home page, kept in the session, UTC until they chose one; the same when a form
/// is shown and when it is sent, as long as they choose no other in between.
pub fn zone() -> chrono_tz::Tz {
    let chosen = bails::current::request()
        .and_then(|request| request.session::<Visit>().ok().and_then(|visit| visit.zone.clone()));
    chosen.and_then(|name| name.parse().ok()).unwrap_or(chrono_tz::UTC)
}

/// The application's name, as its pages show it.
pub const TITLE: &str = "Shop admin";

/// The style of its pages until the user chooses one: the name of a theme of Bails Widgets.
pub const THEME: &str = "browser";

/// The menu: the key of the caption of each schema with a page, and the path of the page of each of its tables with the
/// key of its caption, texts of `menu.ftl`.
pub const MENU: &[(&str, &[(&str, &str)])] = &[
    (
        "schema-public",
        &[
            ("/public/actor", "table-public-actor"),
            ("/public/film", "table-public-film"),
            ("/public/film_actor", "table-public-film_actor"),
            ("/public/film_list", "table-public-film_list"),
            ("/public/language", "table-public-language"),
            ("/public/rating_fee", "table-public-rating_fee"),
        ],
    ),
    (
        "schema-sales",
        &[
            ("/sales/note", "table-sales-note"),
            ("/sales/badge", "table-sales-badge"),
            ("/sales/coupon", "table-sales-coupon"),
            ("/sales/import_log", "table-sales-import_log"),
            ("/sales/payment", "table-sales-payment"),
            ("/sales/refund", "table-sales-refund"),
            ("/sales/rental", "table-sales-rental"),
            ("/sales/revenue", "table-sales-revenue"),
        ],
    ),
];

/// The route of each table's pages, and the table by its name in `admin.toml`, whose right to read they need.
pub const TABLES: &[(&str, &str)] = &[
    ("/public/actor", "public.actor"),
    ("/public/film", "public.film"),
    ("/public/film/language_id", "public.film"),
    ("/public/film_actor", "public.film_actor"),
    ("/public/film_list", "public.film_list"),
    ("/public/language", "public.language"),
    ("/public/rating_fee", "public.rating_fee"),
    ("/sales/note", "sales.Note"),
    ("/sales/badge", "sales.badge"),
    ("/sales/coupon", "sales.coupon"),
    ("/sales/import_log", "sales.import_log"),
    ("/sales/payment", "sales.payment"),
    ("/sales/refund", "sales.refund"),
    ("/sales/rental", "sales.rental"),
    ("/sales/rental/film_id", "sales.rental"),
    ("/sales/revenue", "sales.revenue"),
];

/// A JSON value kept as its text, which the page's state, kept with postcard, reads back.
mod json_text {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(value: &Option<serde_json::Value>, serializer: S) -> Result<S::Ok, S::Error> {
        value.as_ref().map(ToString::to_string).serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<serde_json::Value>, D::Error> {
        Option::<String>::deserialize(deserializer)?
            .map(|text| serde_json::from_str(&text).map_err(serde::de::Error::custom))
            .transpose()
    }
}
