//! The PostgreSQL server of the tests and the shop's database on it.

use bails_crudifier::{Database, ReadOptions, read_schema};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

/// The URL of the PostgreSQL server of the tests, and the container that serves it, kept while the test runs.
pub async fn server() -> (String, Option<Box<dyn std::any::Any>>) {
    if let Ok(url) = std::env::var("BAILS_CRUDIFIER_PG_URL") {
        return (url, None);
    }
    #[cfg(feature = "containers")]
    {
        use testcontainers_modules::postgres::Postgres;
        use testcontainers_modules::testcontainers::ImageExt;
        use testcontainers_modules::testcontainers::runners::AsyncRunner;

        let container = Postgres::default()
            .with_tag("17-alpine")
            .start()
            .await
            .expect("PostgreSQL starts");
        let port = container.get_host_port_ipv4(5432).await.unwrap();
        (
            format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres"),
            Some(Box::new(container)),
        )
    }
    #[cfg(not(feature = "containers"))]
    panic!("set BAILS_CRUDIFIER_PG_URL to a PostgreSQL server, or run with the feature `containers`")
}

/// A new database `name` on the server, holding the shop.
pub async fn shop(name: &str) -> (PgPool, Option<Box<dyn std::any::Any>>) {
    let (_url, pool, container) = shop_at(name).await;
    (pool, container)
}

/// A new database `name` on the server, holding the shop, and its URL.
pub async fn shop_at(name: &str) -> (String, PgPool, Option<Box<dyn std::any::Any>>) {
    let (url, container) = server().await;
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .expect("PostgreSQL answers");
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "drop database if exists {name} with (force)"
    )))
    .execute(&admin)
    .await
    .unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("create database {name}")))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;

    let mut url = url::Url::parse(&url).unwrap();
    url.set_path(name);
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(url.as_str())
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("../fixtures/shop.sql"))
        .execute(&pool)
        .await
        .expect("the shop is created");
    (url.to_string(), pool, container)
}

pub async fn read(name: &str) -> (Database, PgPool, Option<Box<dyn std::any::Any>>) {
    let (pool, container) = shop(name).await;
    let database = read_schema(&pool, &ReadOptions::default())
        .await
        .expect("the schema is read");
    (database, pool, container)
}
