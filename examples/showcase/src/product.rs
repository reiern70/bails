//! The shop's products and their table of SQLite: what a product is, how it reads itself from a row and binds the
//! columns it writes, the table's schema, the products it starts with, and the records of the table.

use std::fmt;

use bails::data::Identifiable;
use bails::data::group::Period;
use bails_sqlx::Sqlite;
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use bails_sqlx::sqlx::sqlite::{SqlitePool, SqlitePoolOptions, SqliteRow};
use bails_sqlx::sqlx::{self, FromRow, Row};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::store::{self, Pick};

/// The category of a product, one of four. Its name is the shop's data, as a product's name is: not translated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Category {
    /// Books.
    Books,
    /// Things for the garden.
    Garden,
    /// Things for the kitchen.
    Kitchen,
    /// Toys.
    Toys,
}

impl Category {
    /// The categories, in the order the drop-down offers them.
    pub const ALL: [Category; 4] = [Category::Books, Category::Garden, Category::Kitchen, Category::Toys];

    /// Its name, as the table stores it and the page shows it.
    pub fn name(self) -> &'static str {
        match self {
            Category::Books => "Books",
            Category::Garden => "Garden",
            Category::Kitchen => "Kitchen",
            Category::Toys => "Toys",
        }
    }

    /// The category named `name`, if there is one.
    pub fn named(name: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|category| category.name() == name)
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A product of the shop, a row of the table `product`.
///
/// The fields the form edits are optional, so a new product's dialog starts empty; the form requires each, so a
/// product saved has them all. The table's rows are this struct serialized: the price as a text, `"12.50"`, the
/// category by its name and the date as `2026-12-31`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Product {
    /// Its key, which the database gives it.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// Its price, in the shop's currency, with cents. As a text, which the page's state, kept with postcard, reads
    /// back: `Decimal`'s own `Deserialize` reads a number or a text, which postcard cannot tell apart.
    #[serde(with = "rust_decimal::serde::str_option")]
    pub price: Option<Decimal>,
    /// Its category.
    pub category: Option<Category>,
    /// The day it was added to the shop.
    pub added: Option<NaiveDate>,
    /// The warehouse it is stored in, if any (#536).
    pub warehouse: Option<Pick>,
}

impl Identifiable for Product {
    type Id = i64;

    fn id(&self) -> Option<i64> {
        (self.id != 0).then_some(self.id)
    }
}

/// `price` in cents, as the table keeps it, so that it sorts as a number.
fn cents(price: Decimal) -> Option<i64> {
    i64::try_from((price * Decimal::ONE_HUNDRED).round()).ok()
}

impl FromRow<'_, SqliteRow> for Product {
    fn from_row(row: &SqliteRow) -> Result<Self, sqlx::Error> {
        let category: String = row.try_get("category")?;
        let added: String = row.try_get("added")?;
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            price: Some(Decimal::new(row.try_get("price_cents")?, 2)),
            category: Some(Category::named(&category).ok_or_else(|| decode("category", category.clone()))?),
            added: Some(added.parse().map_err(|_| decode("added", added.clone()))?),
            warehouse: {
                let id: Option<i64> = row.try_get("warehouse_id")?;
                let name: Option<String> = row.try_get("warehouse_name")?;
                id.zip(name).map(|(id, name)| Pick::new(id, name))
            },
        })
    }
}

/// The error of a column whose text is none of the values it holds.
fn decode(column: &str, text: String) -> sqlx::Error {
    sqlx::Error::ColumnDecode {
        index: column.to_owned(),
        source: format!("`{text}` is not a value of the column").into(),
    }
}

impl TableRecord<sqlx::Sqlite> for Product {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Sqlite>) {
        values
            .add(self.name.as_str())
            .add(self.price.and_then(cents))
            .add(self.category.map(Category::name))
            .add(self.added.map(|added| added.to_string()))
            .add(self.warehouse.as_ref().map(|pick| pick.id))
            .add(self.warehouse.as_ref().map(|pick| pick.label.as_str()));
    }
}

/// The table's schema: the key and the version, which [`SqlCrud`] keep, and the columns of a product, its price in
/// cents.
pub const SCHEMA: &str = "CREATE TABLE product (
    id INTEGER PRIMARY KEY,
    version BIGINT NOT NULL,
    name TEXT NOT NULL,
    price_cents BIGINT NOT NULL,
    category TEXT NOT NULL,
    added TEXT NOT NULL,
    warehouse_id BIGINT,
    warehouse_name TEXT
)";

/// The products the shop starts with: their names, categories, prices in cents and the days they were added.
pub const CATALOGUE: [(&str, Category, i64, &str); 40] = [
    ("A Field Guide to Birds", Category::Books, 2450, "2026-01-08"),
    ("Garden hose", Category::Garden, 3299, "2026-01-19"),
    ("Chef's knife", Category::Kitchen, 4999, "2026-01-27"),
    ("Wooden blocks", Category::Toys, 2499, "2026-01-04"),
    ("Bread Baking Basics", Category::Books, 1899, "2026-02-14"),
    ("Pruning shears", Category::Garden, 1849, "2026-02-03"),
    ("Cast iron skillet", Category::Kitchen, 3875, "2026-02-22"),
    ("Kite", Category::Toys, 1575, "2026-02-09"),
    ("The Patient Gardener", Category::Books, 2175, "2026-03-02"),
    ("Watering can", Category::Garden, 1475, "2026-03-15"),
    ("Cutting board", Category::Kitchen, 2250, "2026-03-28"),
    ("Jigsaw puzzle", Category::Toys, 1825, "2026-03-21"),
    ("Knots and Splices", Category::Books, 1250, "2026-04-21"),
    ("Seed starter kit", Category::Garden, 2150, "2026-04-02"),
    ("Salad spinner", Category::Kitchen, 1725, "2026-04-13"),
    ("Spinning top", Category::Toys, 650, "2026-04-27"),
    ("Stars for Beginners", Category::Books, 1595, "2026-05-09"),
    ("Compost bin", Category::Garden, 5900, "2026-05-27"),
    ("Coffee grinder", Category::Kitchen, 4450, "2026-05-18"),
    ("Toy train", Category::Toys, 4299, "2026-05-03"),
    ("Soups of the World", Category::Books, 2799, "2026-06-30"),
    ("Garden gloves", Category::Garden, 899, "2026-06-11"),
    ("Measuring cups", Category::Kitchen, 950, "2026-06-24"),
    ("Marbles", Category::Toys, 599, "2026-06-06"),
    ("Bedtime Stories", Category::Books, 1100, "2026-07-17"),
    ("Wheelbarrow", Category::Garden, 8950, "2026-07-04"),
    ("Teapot", Category::Kitchen, 2975, "2026-07-29"),
    ("Rag doll", Category::Toys, 2199, "2026-07-11"),
    ("Maps of Old Panama", Category::Books, 3450, "2026-08-03"),
    ("Bird feeder", Category::Garden, 2425, "2026-08-22"),
    ("Mixing bowls", Category::Kitchen, 2675, "2026-08-14"),
    ("Yo-yo", Category::Toys, 499, "2026-08-28"),
    ("Rivers and Lakes", Category::Books, 1925, "2026-09-12"),
    ("Rake", Category::Garden, 1999, "2026-09-30"),
    ("Pepper mill", Category::Kitchen, 1650, "2026-10-01"),
    ("Building bricks", Category::Toys, 5499, "2026-09-19"),
    ("The Quiet Kitchen", Category::Books, 2299, "2026-10-25"),
    ("Hand trowel", Category::Garden, 799, "2026-11-06"),
    ("Apron", Category::Kitchen, 1399, "2026-11-19"),
    ("Paper airplanes kit", Category::Toys, 1150, "2026-10-14"),
];

/// The product of the catalogue with key `id`, from `1`, as the database gave the keys.
pub fn product(id: i64) -> Option<Product> {
    let (name, category, price, added) = CATALOGUE.get(usize::try_from(id).ok()?.checked_sub(1)?)?;
    Some(Product {
        id,
        name: (*name).to_owned(),
        price: Some(Decimal::new(*price, 2)),
        category: Some(*category),
        added: Some(added.parse().expect("a date of the catalogue")),
        warehouse: None,
    })
}

/// A database of SQLite in memory, with the table of the products and the catalogue in it, their keys from `1` in
/// its order.
///
/// # Panics
///
/// When SQLite does not open, or refuses the schema: a mistake of the example, which its tests find.
pub async fn database() -> SqlitePool {
    database_with(&CATALOGUE).await
}

/// A database of SQLite in memory, with the table of the products and `catalogue` in it, their keys from `1` in its
/// order: their names, categories, prices in cents and the days they were added.
///
/// # Panics
///
/// As [`database`].
pub async fn database_with(catalogue: &[(&str, Category, i64, &str)]) -> SqlitePool {
    // One connection, kept as long as the pool: each connection to `sqlite::memory:` has a database of its own.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await
        .expect("SQLite opens");
    sqlx::query(SCHEMA).execute(&pool).await.expect("the table is created");
    for &(name, category, price, added) in catalogue {
        sqlx::query("INSERT INTO product (version, name, price_cents, category, added) VALUES (1, ?, ?, ?, ?)")
            .bind(name)
            .bind(price)
            .bind(category.name())
            .bind(added)
            .execute(&pool)
            .await
            .expect("a product of the catalogue is added");
    }
    let mut connection = pool.acquire().await.expect("SQLite gives its connection");
    store::create(&mut connection)
        .await
        .expect("the shop's other tables are created");
    pool
}

/// A database of SQLite in memory, made with the table of the products and the catalogue in it once the showcase first
/// reads it: so the showcase's builder, which runs before any runtime, needs no `await`.
pub fn lazy_database() -> SqlitePool {
    SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .after_connect(|connection, _meta| {
            Box::pin(async move {
                sqlx::query(SCHEMA).execute(&mut *connection).await?;
                for &(name, category, price, added) in &CATALOGUE {
                    sqlx::query(
                        "INSERT INTO product (version, name, price_cents, category, added) VALUES (1, ?, ?, ?, ?)",
                    )
                    .bind(name)
                    .bind(price)
                    .bind(category.name())
                    .bind(added)
                    .execute(&mut *connection)
                    .await?;
                }
                store::create(connection).await
            })
        })
        .connect_lazy("sqlite::memory:")
        .expect("the address of SQLite in memory")
}

/// The products in the database of `pool`: written with their key and version, searched by name and category,
/// sorted by name, price and the day they were added.
pub type Products = SqlCrud<Sqlite, Product>;

/// The [`Products`] of the table `product` in the database of `pool`. Every user sees all of them; an application
/// whose users see only some keeps them with [`SqlCrud::scope`].
pub fn products(pool: SqlitePool) -> Products {
    let table = Table::new("product")
        .columns([
            "name",
            "price_cents",
            "category",
            "added",
            "warehouse_id",
            "warehouse_name",
        ])
        .searched(["name", "category", "warehouse_name"])
        .sort("name", "name")
        .sort("price", "price_cents")
        .sort("category", "category")
        .sort("added", "added")
        .sort("warehouse", "warehouse_name")
        .filter("name", "name", Filtered::Text)
        .filter("category", "category", Filtered::Values)
        .filter("added", "added", Filtered::Date)
        .filter("added_year", "added", Filtered::Period(Period::Year))
        .filter("warehouse", "warehouse_id", Filtered::Reference)
        .filter("warehouse_name", "warehouse_name", Filtered::Text)
        .filter("price", "price_cents", Filtered::Number)
        .filter("categories", "category", Filtered::Values);
    SqlCrud::new(pool, table)
}
