//! The records of the shop's demo, `/shop`: a session's own, the same as Advanced Widgets' demo starts with.

use std::collections::BTreeMap;

use bails::data::{CrudProvider, DataProvider, Identifiable, Query, Saved, Versioned, Written};
use bails::{Error, ErrorKind, PageContext, Result};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::Kept;
use crate::names;
use crate::store::{Customer, Order, Pick, STARTING_CUSTOMERS, STARTING_WAREHOUSES, Warehouse};

/// The most records of a kind a session holds.
pub const MOST: usize = 500;

/// The longest name, and e-mail address.
pub const MAX_NAME: usize = 80;
pub const MAX_EMAIL: usize = 120;

/// The products a shop starts with: their names, their prices in cents and their warehouses' keys.
const STARTING_PRODUCTS: [(&str, i64, Option<i64>); 6] = [
    ("Garden hose", 3299, Some(1)),
    ("Chef's knife", 4999, Some(1)),
    ("Kite", 1575, Some(2)),
    ("Teapot", 2975, Some(3)),
    ("Rake", 1999, Some(2)),
    ("Marbles", 599, None),
];

/// The orders a shop starts with: their customers' keys, their products' and how many.
const STARTING_ORDERS: [(i64, i64, u32); 4] = [(1, 1, 1), (2, 3, 2), (3, 4, 1), (1, 6, 3)];

/// A product of the shop.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: i64,
    pub name: String,
    /// As text: a session's encoding has no decimals.
    #[serde(with = "rust_decimal::serde::str_option")]
    pub price: Option<Decimal>,
    pub warehouse: Option<Pick>,
}

impl Identifiable for Item {
    type Id = i64;

    fn id(&self) -> Option<i64> {
        Some(self.id).filter(|id| *id != 0)
    }
}

/// A record the shop keeps.
pub trait Stocked: Identifiable<Id = i64> + Clone + Send + Sync + 'static {
    /// Its name, which the search looks into.
    fn name(&self) -> String;

    fn set_id(&mut self, id: i64);

    /// Whether its texts are no longer than a form takes.
    fn is_short(&self) -> bool;

    /// Its table in the shop.
    fn table(shop: &ShopRecords) -> &Table<Self>;

    fn table_mut(shop: &mut ShopRecords) -> &mut Table<Self>;
}

macro_rules! stocked {
    ($record:ty, $table:ident, $name:expr, $short:expr) => {
        impl Stocked for $record {
            fn name(&self) -> String {
                $name(self)
            }

            fn set_id(&mut self, id: i64) {
                self.id = id;
            }

            fn is_short(&self) -> bool {
                $short(self)
            }

            fn table(shop: &ShopRecords) -> &Table<Self> {
                &shop.$table
            }

            fn table_mut(shop: &mut ShopRecords) -> &mut Table<Self> {
                &mut shop.$table
            }
        }
    };
}

fn is_within(text: &str, most: usize) -> bool {
    text.chars().count() <= most
}

fn label(pick: Option<&Pick>) -> &str {
    pick.map(|pick| pick.label.as_str()).unwrap_or_default()
}

stocked!(
    Customer,
    customers,
    |customer: &Customer| customer.name.clone(),
    |customer: &Customer| is_within(&customer.name, MAX_NAME) && is_within(&customer.email, MAX_EMAIL)
);
stocked!(
    Warehouse,
    warehouses,
    |warehouse: &Warehouse| warehouse.name.clone(),
    |warehouse: &Warehouse| is_within(&warehouse.name, MAX_NAME) && is_within(&warehouse.city, MAX_NAME)
);
stocked!(
    Item,
    products,
    |item: &Item| item.name.clone(),
    |item: &Item| is_within(&item.name, MAX_NAME) && is_within(label(item.warehouse.as_ref()), MAX_NAME)
);
stocked!(
    Order,
    orders,
    |order: &Order| format!("{} {}", label(order.customer.as_ref()), label(order.product.as_ref())),
    |order: &Order| is_within(label(order.customer.as_ref()), MAX_NAME)
        && is_within(label(order.product.as_ref()), MAX_NAME)
);

/// The records of a kind, by key, each with its version.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Table<R> {
    rows: BTreeMap<i64, (u64, R)>,
    /// The last key given, so that none is given twice.
    last: i64,
}

impl<R: Stocked> Table<R> {
    fn of(records: impl IntoIterator<Item = R>) -> Self {
        let mut table = Self {
            rows: BTreeMap::new(),
            last: 0,
        };
        for record in records {
            table.add(&record);
        }
        table
    }

    /// Whether it holds as many records as it may.
    pub fn is_full(&self) -> bool {
        self.rows.len() >= MOST
    }

    fn get(&self, id: i64) -> Option<&R> {
        self.rows.get(&id).map(|(_, record)| record)
    }

    /// The records whose name holds `text`, regardless of case and accents.
    fn named<'t>(&'t self, text: &str) -> impl Iterator<Item = &'t R> + use<'t, R> {
        let typed = names::fold(text.trim());
        self.rows
            .values()
            .map(|(_, record)| record)
            .filter(move |record| typed.is_empty() || names::fold(&record.name()).contains(&typed))
    }

    /// Adds `record` with a key of its own; `None` when the table is full.
    fn add(&mut self, record: &R) -> Option<i64> {
        if self.is_full() {
            return None;
        }
        self.last = self.last.checked_add(1)?;
        let mut record = record.clone();
        record.set_id(self.last);
        self.rows.insert(self.last, (0, record));
        Some(self.last)
    }

    /// Writes `record` over the one of its key, when that is still at `version`.
    fn update(&mut self, id: i64, record: &R, version: u64) -> bool {
        match self.rows.get_mut(&id) {
            Some(held) if held.0 == version => {
                *held = (version + 1, record.clone());
                true
            }
            _ => false,
        }
    }

    fn delete(&mut self, id: i64, version: u64) -> Written {
        match self.rows.get(&id) {
            None => Written::Gone,
            Some((held, _)) if *held != version => Written::Changed,
            Some(_) => {
                self.rows.remove(&id);
                Written::Done
            }
        }
    }
}

/// The shop of a session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShopRecords {
    customers: Table<Customer>,
    warehouses: Table<Warehouse>,
    products: Table<Item>,
    orders: Table<Order>,
}

impl Default for ShopRecords {
    fn default() -> Self {
        fn pick<R: Stocked>(table: &Table<R>, id: i64) -> Option<Pick> {
            table.get(id).map(|record| Pick::new(id, record.name()))
        }
        let customers = Table::of(STARTING_CUSTOMERS.map(|(name, email)| Customer {
            name: name.to_owned(),
            email: email.to_owned(),
            ..Customer::default()
        }));
        let warehouses = Table::of(STARTING_WAREHOUSES.map(|(name, city)| Warehouse {
            name: name.to_owned(),
            city: city.to_owned(),
            ..Warehouse::default()
        }));
        let products = Table::of(STARTING_PRODUCTS.map(|(name, cents, warehouse)| Item {
            name: name.to_owned(),
            price: Some(Decimal::new(cents, 2)),
            warehouse: warehouse.and_then(|id| pick(&warehouses, id)),
            ..Item::default()
        }));
        let orders = Table::of(STARTING_ORDERS.map(|(customer, product, quantity)| Order {
            customer: pick(&customers, customer),
            product: pick(&products, product),
            quantity: Some(quantity),
            ..Order::default()
        }));
        Self {
            customers,
            warehouses,
            products,
            orders,
        }
    }
}

/// The records of kind `R` of the request's session.
pub struct Stock<R>(std::marker::PhantomData<fn() -> R>);

impl<R> Stock<R> {
    pub const fn new() -> Self {
        Self(std::marker::PhantomData)
    }
}

impl<R> Clone for Stock<R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R> Copy for Stock<R> {}

/// What `read` finds in the table of `R` of the request's session, which starts with a shop of its own.
fn read<R: Stocked, T>(cx: &PageContext<'_>, read: impl FnOnce(&Table<R>) -> T) -> Result<T> {
    let kept = cx.session::<Kept>()?;
    Ok(match &kept.shop {
        Some(shop) => read(R::table(shop)),
        None => read(R::table(&ShopRecords::default())),
    })
}

fn write<R: Stocked, T>(cx: &PageContext<'_>, write: impl FnOnce(&mut Table<R>) -> T) -> Result<T> {
    let mut kept = cx.session::<Kept>()?;
    Ok(write(R::table_mut(kept.shop.get_or_insert_default())))
}

impl<R: Stocked> DataProvider for Stock<R> {
    type Row = R;
    type Filter = String;

    async fn count(&self, filter: &String, cx: &PageContext<'_>) -> Result<u64> {
        read(cx, |table: &Table<R>| table.named(filter).count() as u64)
    }

    async fn rows(&self, query: &Query<'_, String>, cx: &PageContext<'_>) -> Result<Vec<R>> {
        read(cx, |table: &Table<R>| {
            let found: Vec<&R> = table.named(query.filter).collect();
            query.slice(&found).iter().map(|record| (*record).clone()).collect()
        })
    }

    async fn row(&self, id: &i64, cx: &PageContext<'_>) -> Result<Option<R>> {
        read(cx, |table: &Table<R>| table.get(*id).cloned())
    }
}

impl<R: Stocked> CrudProvider for Stock<R> {
    async fn find(&self, id: &i64, cx: &PageContext<'_>) -> Result<Option<Versioned<R>>> {
        read(cx, |table: &Table<R>| {
            table.rows.get(id).map(|(version, record)| Versioned {
                record: record.clone(),
                version: *version,
            })
        })
    }

    async fn save(&self, record: &R, version: Option<u64>, cx: &PageContext<'_>) -> Result<Saved<i64>> {
        if !record.is_short() {
            return Err(Error::new(ErrorKind::BadRequest, "a text of the record is too long"));
        }
        write(cx, |table: &mut Table<R>| match (record.id(), version) {
            (None, _) => table
                .add(record)
                .map(Saved::Inserted)
                .ok_or_else(|| Error::new(ErrorKind::TooLarge, "the shop holds no more records of this kind")),
            (Some(id), Some(version)) if table.update(id, record, version) => Ok(Saved::Updated),
            _ => Ok(Saved::Stale),
        })?
    }

    async fn delete(&self, id: &i64, version: u64, cx: &PageContext<'_>) -> Result<Written> {
        write(cx, |table: &mut Table<R>| table.delete(*id, version))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shop_starts_as_advanced_widgets_demo_does() {
        let shop = ShopRecords::default();
        assert_eq!(shop.customers.rows.len(), 8);
        assert_eq!(shop.warehouses.rows.len(), 3);
        let hose = shop.products.get(1).expect("a product");
        assert_eq!(hose.price, Some(Decimal::new(3299, 2)));
        assert_eq!(label(hose.warehouse.as_ref()), "Central");
        assert_eq!(shop.products.get(6).expect("a product").warehouse, None);
        assert_eq!(shop.orders.get(4).expect("an order").name(), "Ana Morales Marbles");
    }

    #[test]
    fn a_record_is_written_at_its_version_alone_and_its_key_is_not_given_again() {
        let mut table = ShopRecords::default().customers;
        let mut ana = table.get(1).expect("a customer").clone();
        ana.name = "Ana Ruiz".to_owned();
        assert!(table.update(1, &ana, 0));
        assert!(!table.update(1, &ana, 0));
        assert_eq!(table.named("RUIZ").count(), 1);
        assert_eq!(table.delete(8, 1), Written::Changed);
        assert_eq!(table.delete(8, 0), Written::Done);
        assert_eq!(table.delete(8, 0), Written::Gone);
        assert_eq!(table.add(&ana), Some(9));
    }

    #[test]
    fn a_table_holds_so_many_records_at_most() {
        let mut table = Table::of((0..MOST).map(|_| Customer::default()));
        assert!(table.is_full());
        assert_eq!(table.add(&Customer::default()), None);
    }
}
