//! The customers of the showcase's pages (#38), the same 10,000 on both sides: in PostgreSQL, where `bench/schema.sql`
//! makes them, or in memory, to measure the pages without a database.

use std::sync::{Arc, RwLock};

use bails::data::{Query, SortOrder};
use bails::{Error, Keyed, Result};
use serde::{Deserialize, Serialize};
use sqlx::postgres::{PgPool, PgPoolOptions};

use crate::CITIES;

/// How many customers there are.
const COUNT: i32 = 10_000;

/// How many connections the pool has, as Wicket's.
const CONNECTIONS: u32 = 10;

/// A customer, as the table shows it and the form edits it.
#[derive(Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Customer {
    pub id: i32,
    pub name: String,
    pub email: String,
    pub city: String,
    pub credit: i32,
}

impl Keyed for Customer {
    type Key = i32;

    fn key(&self) -> i32 {
        self.id
    }
}

/// Customer `id`: the names' order is not that of the numbers. `bench/schema.sql` and the Wicket side make the same.
fn customer(id: i32) -> Customer {
    let mixed = id * 7919 % 10_007;
    Customer {
        id,
        name: format!("Customer {mixed:05}"),
        email: format!("customer{id}@example.com"),
        city: CITIES[(id as usize * 7) % CITIES.len()].to_owned(),
        credit: id * 13 % 5000,
    }
}

/// The customers in memory, customer `id` at `id - 1`, and their places in the orders the table sorts them in, kept as they change.
pub struct Memory {
    rows: Vec<Customer>,
    by_name: Vec<u32>,
    by_city: Vec<u32>,
}

impl Memory {
    fn new() -> Self {
        let mut memory = Self {
            rows: (1..=COUNT).map(customer).collect(),
            by_name: (0..COUNT as u32).collect(),
            by_city: (0..COUNT as u32).collect(),
        };
        memory.sort();
        memory
    }

    fn sort(&mut self) {
        let rows = &self.rows;
        self.by_name.sort_by_key(|at| (&rows[*at as usize].name, *at));
        self.by_city.sort_by_key(|at| (&rows[*at as usize].city, *at));
    }

    fn at(&self, sort: Option<&str>, place: usize) -> &Customer {
        &self.rows[match sort {
            Some("name") => self.by_name[place] as usize,
            Some("city") => self.by_city[place] as usize,
            _ => place,
        }]
    }

    fn page(&self, query: &Query<'_, String>) -> Vec<Customer> {
        let sort = query.sort.map(|sort| sort.key.as_str());
        let descending = query.sort.is_some_and(|sort| sort.order == SortOrder::Descending);
        let len = self.rows.len();
        (0..len)
            .map(|place| self.at(sort, if descending { len - 1 - place } else { place }))
            .filter(|row| row.name.contains(query.filter.as_str()))
            .skip(query.first as usize)
            .take(query.count as usize)
            .cloned()
            .collect()
    }
}

/// Where the customers are.
#[derive(Clone)]
pub enum Customers {
    Memory(Arc<RwLock<Memory>>),
    Postgres(PgPool),
}

fn database(error: sqlx::Error) -> Error {
    Error::internal("the database failed", error)
}

/// `text` anywhere, as a pattern of `LIKE`.
fn pattern(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    format!("%{escaped}%")
}

impl Customers {
    pub fn in_memory() -> Self {
        Self::Memory(Arc::new(RwLock::new(Memory::new())))
    }

    /// Those of the PostgreSQL at `url`, its connections open before the first request, as HikariCP opens them. The
    /// pool does not ping a connection each time it lends it, as HikariCP does not when it was used just before.
    pub async fn connect(url: &str) -> Self {
        let pool = PgPoolOptions::new()
            .max_connections(CONNECTIONS)
            .min_connections(CONNECTIONS)
            .test_before_acquire(false)
            .connect(url)
            .await
            .expect("PostgreSQL answers");
        Self::Postgres(pool)
    }

    pub async fn count(&self, filter: &str) -> Result<u64> {
        let pool = match self {
            Self::Memory(memory) => {
                let memory = memory.read().unwrap();
                return Ok(match filter {
                    "" => memory.rows.len(),
                    _ => memory.rows.iter().filter(|row| row.name.contains(filter)).count(),
                } as u64);
            }
            Self::Postgres(pool) => pool,
        };
        let count: i64 = if filter.is_empty() {
            sqlx::query_scalar("SELECT COUNT(*) FROM customer")
                .fetch_one(pool)
                .await
        } else {
            sqlx::query_scalar("SELECT COUNT(*) FROM customer WHERE name LIKE $1")
                .bind(pattern(filter))
                .fetch_one(pool)
                .await
        }
        .map_err(database)?;
        Ok(count as u64)
    }

    pub async fn page(&self, query: &Query<'_, String>) -> Result<Vec<Customer>> {
        let pool = match self {
            Self::Memory(memory) => return Ok(memory.read().unwrap().page(query)),
            Self::Postgres(pool) => pool,
        };
        let order = match query.sort.map(|sort| (sort.key.as_str(), sort.order)) {
            Some(("name", SortOrder::Ascending)) => "name, id",
            Some(("name", SortOrder::Descending)) => "name DESC, id DESC",
            Some(("city", SortOrder::Ascending)) => "city, id",
            Some(("city", SortOrder::Descending)) => "city DESC, id DESC",
            _ => "id",
        };
        let (limit, offset) = (query.count as i64, query.first as i64);
        if query.filter.is_empty() {
            let sql = format!("SELECT id, name, email, city, credit FROM customer ORDER BY {order} LIMIT $1 OFFSET $2");
            sqlx::query_as(sqlx::AssertSqlSafe(sql.as_str()))
                .bind(limit)
                .bind(offset)
                .fetch_all(pool)
                .await
        } else {
            let sql = format!(
                "SELECT id, name, email, city, credit FROM customer WHERE name LIKE $1 ORDER BY {order} \
                 LIMIT $2 OFFSET $3"
            );
            sqlx::query_as(sqlx::AssertSqlSafe(sql.as_str()))
                .bind(pattern(query.filter))
                .bind(limit)
                .bind(offset)
                .fetch_all(pool)
                .await
        }
        .map_err(database)
    }

    pub async fn find(&self, id: i32) -> Result<Option<Customer>> {
        match self {
            Self::Memory(memory) => {
                let memory = memory.read().unwrap();
                Ok(memory.rows.get((id - 1) as usize).cloned())
            }
            Self::Postgres(pool) => sqlx::query_as("SELECT id, name, email, city, credit FROM customer WHERE id = $1")
                .bind(id)
                .fetch_optional(pool)
                .await
                .map_err(database),
        }
    }

    pub async fn save(&self, customer: &Customer) -> Result<()> {
        match self {
            Self::Memory(memory) => {
                let mut memory = memory.write().unwrap();
                let Some(row) = memory.rows.get_mut((customer.id - 1) as usize) else {
                    return Ok(());
                };
                let sorts = row.name != customer.name || row.city != customer.city;
                *row = customer.clone();
                if sorts {
                    memory.sort();
                }
                Ok(())
            }
            Self::Postgres(pool) => {
                sqlx::query("UPDATE customer SET name = $1, email = $2, city = $3, credit = $4 WHERE id = $5")
                    .bind(&customer.name)
                    .bind(&customer.email)
                    .bind(&customer.city)
                    .bind(customer.credit)
                    .bind(customer.id)
                    .execute(pool)
                    .await
                    .map_err(database)?;
                Ok(())
            }
        }
    }
}
