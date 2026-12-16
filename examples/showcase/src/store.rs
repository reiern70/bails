//! The shop's users, warehouses and orders, next to its [products](crate::product), in the same database of SQLite
//! (#536): what each is, how it reads itself from a row and binds the columns it writes, the tables' schemas, the rows
//! they start with, and their records.
//!
//! An order names a user and a product, and a product the warehouse it is stored in, as a [`Pick`]: the key and the
//! name it had when it was chosen, which the row keeps, as an order keeps what was ordered.

use bails::data::{
    CrudProvider, DataProvider, Filters, IdOf, Identifiable, Query, Reference, Saved, Versioned, Written,
};
use bails::{Error, ErrorKind, Keyed, PageContext, Result};
use bails_sqlx::Sqlite;
use bails_sqlx::records::{SqlCrud, Table, TableRecord, Values};
use bails_sqlx::sqlx::sqlite::SqliteRow;
use bails_sqlx::sqlx::{self, FromRow, Row, SqliteConnection};
use serde::{Deserialize, Serialize};

use crate::product::Products;

/// A record another one names: its key and its name, as they were when it was chosen.
pub type Pick = Reference<i64>;

/// The pick of the columns `id` and `name` of `row`, when the row names one.
fn pick_of_row(row: &SqliteRow, id: &str, name: &str) -> std::result::Result<Option<Pick>, sqlx::Error> {
    let id: Option<i64> = row.try_get(id)?;
    let name: Option<String> = row.try_get(name)?;
    Ok(id.zip(name).map(|(id, name)| Pick::new(id, name)))
}

/// A user of the shop, a row of the table `customer`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Customer {
    /// Its key, which the database gives it.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// Its e-mail address.
    pub email: String,
}

/// A warehouse of the shop, a row of the table `warehouse`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Warehouse {
    /// Its key, which the database gives it.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// The city it is in.
    pub city: String,
}

/// An order of a product by a user, a row of the table `shop_order`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Order {
    /// Its key, which the database gives it.
    pub id: i64,
    /// The user who ordered.
    pub customer: Option<Pick>,
    /// The product ordered.
    pub product: Option<Pick>,
    /// How many of it.
    pub quantity: Option<u32>,
}

macro_rules! identifiable {
    ($($record:ty),*) => {
        $(impl Identifiable for $record {
            type Id = i64;

            fn id(&self) -> Option<i64> {
                (self.id != 0).then_some(self.id)
            }
        })*
    };
}

identifiable!(Customer, Warehouse, Order);

impl FromRow<'_, SqliteRow> for Customer {
    fn from_row(row: &SqliteRow) -> std::result::Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            email: row.try_get("email")?,
        })
    }
}

impl TableRecord<sqlx::Sqlite> for Customer {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Sqlite>) {
        values.add(self.name.as_str()).add(self.email.as_str());
    }
}

impl FromRow<'_, SqliteRow> for Warehouse {
    fn from_row(row: &SqliteRow) -> std::result::Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            city: row.try_get("city")?,
        })
    }
}

impl TableRecord<sqlx::Sqlite> for Warehouse {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Sqlite>) {
        values.add(self.name.as_str()).add(self.city.as_str());
    }
}

impl FromRow<'_, SqliteRow> for Order {
    fn from_row(row: &SqliteRow) -> std::result::Result<Self, sqlx::Error> {
        let quantity: i64 = row.try_get("quantity")?;
        Ok(Self {
            id: row.try_get("id")?,
            customer: pick_of_row(row, "customer_id", "customer_name")?,
            product: pick_of_row(row, "product_id", "product_name")?,
            quantity: u32::try_from(quantity).ok(),
        })
    }
}

impl TableRecord<sqlx::Sqlite> for Order {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Sqlite>) {
        let customer = self.customer.as_ref();
        let product = self.product.as_ref();
        values
            .add(customer.map(|pick| pick.id))
            .add(customer.map(|pick| pick.label.as_str()))
            .add(product.map(|pick| pick.id))
            .add(product.map(|pick| pick.label.as_str()))
            .add(self.quantity.map(i64::from));
    }
}

/// The schemas of the tables of users, warehouses and orders.
const SCHEMAS: [&str; 3] = [
    "CREATE TABLE customer (
        id INTEGER PRIMARY KEY,
        version BIGINT NOT NULL,
        name TEXT NOT NULL,
        email TEXT NOT NULL
    )",
    "CREATE TABLE warehouse (
        id INTEGER PRIMARY KEY,
        version BIGINT NOT NULL,
        name TEXT NOT NULL,
        city TEXT NOT NULL
    )",
    "CREATE TABLE shop_order (
        id INTEGER PRIMARY KEY,
        version BIGINT NOT NULL,
        customer_id BIGINT NOT NULL,
        customer_name TEXT NOT NULL,
        product_id BIGINT NOT NULL,
        product_name TEXT NOT NULL,
        quantity BIGINT NOT NULL
    )",
];

/// The users the shop starts with: their names and e-mail addresses, their keys from `1`.
pub const STARTING_CUSTOMERS: [(&str, &str); 8] = [
    ("Ana Morales", "ana@example.com"),
    ("Bruno Keller", "bruno@example.com"),
    ("Chloé Martin", "chloe@example.com"),
    ("Diego Herrera", "diego@example.com"),
    ("Emma Fischer", "emma@example.com"),
    ("Farid Haddad", "farid@example.com"),
    ("Grace Liu", "grace@example.com"),
    ("Hugo Lambert", "hugo@example.com"),
];

/// The cities a warehouse can be in, those it starts in among them.
pub const CITIES: [&str; 6] = ["Boquete", "Chitré", "Colón", "David", "Panamá", "Santiago"];

/// The warehouses the shop starts with: their names and cities, their keys from `1`.
pub const STARTING_WAREHOUSES: [(&str, &str); 3] = [("Central", "Panamá"), ("North", "David"), ("Harbour", "Colón")];

/// The orders the shop starts with: the keys of their users and products, and how many, their keys from `1`.
pub const STARTING_ORDERS: [(i64, i64, i64); 6] = [(1, 2, 1), (2, 7, 2), (3, 4, 1), (1, 11, 3), (5, 20, 1), (6, 18, 2)];

/// Creates the tables of users, warehouses and orders on `connection`, with the rows they start with; the products'
/// must be there, as the orders take their names.
pub async fn create(connection: &mut SqliteConnection) -> std::result::Result<(), sqlx::Error> {
    for schema in SCHEMAS {
        sqlx::query(schema).execute(&mut *connection).await?;
    }
    for (name, email) in STARTING_CUSTOMERS {
        sqlx::query("INSERT INTO customer (version, name, email) VALUES (1, ?, ?)")
            .bind(name)
            .bind(email)
            .execute(&mut *connection)
            .await?;
    }
    for (name, city) in STARTING_WAREHOUSES {
        sqlx::query("INSERT INTO warehouse (version, name, city) VALUES (1, ?, ?)")
            .bind(name)
            .bind(city)
            .execute(&mut *connection)
            .await?;
    }
    for (customer, product, quantity) in STARTING_ORDERS {
        sqlx::query(
            "INSERT INTO shop_order (version, customer_id, customer_name, product_id, product_name, quantity) \
             SELECT 1, customer.id, customer.name, product.id, product.name, ? FROM customer, product \
             WHERE customer.id = ? AND product.id = ?",
        )
        .bind(quantity)
        .bind(customer)
        .bind(product)
        .execute(&mut *connection)
        .await?;
    }
    Ok(())
}

/// The records of one table of the database the request's [`Products`] are in: so the products, users, warehouses
/// and orders of a request are those of one database, which the application, or a visitor of the site, brings.
pub struct BesideProducts<R: 'static> {
    records: fn(sqlx::SqlitePool) -> SqlCrud<Sqlite, R>,
}

impl<R> BesideProducts<R> {
    /// The records `records` makes of the database's pool.
    pub const fn new(records: fn(sqlx::SqlitePool) -> SqlCrud<Sqlite, R>) -> Self {
        Self { records }
    }

    fn of(&self, cx: &PageContext<'_>) -> Result<SqlCrud<Sqlite, R>> {
        let products = cx.extension::<Products>().ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                "the request brings no products in its extensions: the application adds them to every request",
            )
        })?;
        Ok((self.records)(products.pool().clone()))
    }
}

impl<R> Clone for BesideProducts<R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R> Copy for BesideProducts<R> {}

impl<R> DataProvider for BesideProducts<R>
where
    R: Send + Sync + 'static,
    SqlCrud<Sqlite, R>: CrudProvider<Row = R, Filter = Filters>,
{
    type Row = R;
    type Filter = Filters;

    async fn count(&self, filter: &Filters, cx: &PageContext<'_>) -> Result<u64> {
        self.of(cx)?.count(filter, cx).await
    }

    async fn rows(&self, query: &Query<'_, Filters>, cx: &PageContext<'_>) -> Result<Vec<R>> {
        self.of(cx)?.rows(query, cx).await
    }

    async fn row(&self, key: &<R as Keyed>::Key, cx: &PageContext<'_>) -> Result<Option<R>> {
        self.of(cx)?.row(key, cx).await
    }
}

impl<R> CrudProvider for BesideProducts<R>
where
    R: Send + Sync + 'static,
    SqlCrud<Sqlite, R>: CrudProvider<Row = R, Filter = Filters>,
{
    async fn find(&self, id: &IdOf<Self>, cx: &PageContext<'_>) -> Result<Option<Versioned<R>>> {
        self.of(cx)?.find(id, cx).await
    }

    async fn save(&self, record: &R, version: Option<u64>, cx: &PageContext<'_>) -> Result<Saved<IdOf<Self>>> {
        self.of(cx)?.save(record, version, cx).await
    }

    async fn delete(&self, id: &IdOf<Self>, version: u64, cx: &PageContext<'_>) -> Result<Written> {
        self.of(cx)?.delete(id, version, cx).await
    }
}

/// The users of the request's database: searched by name and e-mail address, sorted by both.
pub const CUSTOMERS: BesideProducts<Customer> = BesideProducts::new(customers);

/// The warehouses of the request's database: searched by name and city, sorted by both.
pub const WAREHOUSES: BesideProducts<Warehouse> = BesideProducts::new(warehouses);

/// The orders of the request's database: searched by the names of their users and products, sorted by those and by
/// how many.
pub const ORDERS: BesideProducts<Order> = BesideProducts::new(orders);

/// The users of the database of `pool`.
pub fn customers(pool: sqlx::SqlitePool) -> SqlCrud<Sqlite, Customer> {
    let table = Table::new("customer")
        .columns(["name", "email"])
        .searched(["name", "email"])
        .sort("name", "name")
        .sort("email", "email");
    SqlCrud::new(pool, table)
}

/// The warehouses of the database of `pool`.
pub fn warehouses(pool: sqlx::SqlitePool) -> SqlCrud<Sqlite, Warehouse> {
    let table = Table::new("warehouse")
        .columns(["name", "city"])
        .searched(["name", "city"])
        .sort("name", "name")
        .sort("city", "city");
    SqlCrud::new(pool, table)
}

/// The orders of the database of `pool`.
pub fn orders(pool: sqlx::SqlitePool) -> SqlCrud<Sqlite, Order> {
    let table = Table::new("shop_order")
        .columns(["customer_id", "customer_name", "product_id", "product_name", "quantity"])
        .searched(["customer_name", "product_name"])
        .sort("customer", "customer_name")
        .sort("product", "product_name")
        .sort("quantity", "quantity");
    SqlCrud::new(pool, table)
}

/// The most choices an auto-complete of records shows.
pub const MOST_PICKS: usize = 10;
