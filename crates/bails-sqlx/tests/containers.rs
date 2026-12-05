//! The database store on PostgreSQL, MySQL and MariaDB, each in Docker through testcontainers (#15).
//!
//! They need Docker, so they run only with the feature `containers`, and not in CI:
//! `cargo test -p bails-sqlx --features containers,sqlite --test containers`.

use std::time::Duration;

use bails::state::{InstanceId, SessionId, StateKey, StateStore};
use bails_sqlx::sqlx::mysql::MySqlPoolOptions;
use bails_sqlx::sqlx::postgres::PgPoolOptions;
use bails_sqlx::{DatabaseStore, DatabaseStoreLimits, Dialect, MySqlStore, PostgresStore};
use bails_test::stores::{SessionStoreSuite, StoreSuite};
use bytes::Bytes;
use testcontainers_modules::mariadb::Mariadb;
use testcontainers_modules::mysql::Mysql;
use testcontainers_modules::postgres::Postgres;
use testcontainers_modules::testcontainers::ImageExt;
use testcontainers_modules::testcontainers::runners::AsyncRunner;

#[tokio::test]
async fn the_postgres_store_passes_the_store_suite() {
    let container = Postgres::default()
        .with_tag("17-alpine")
        .start()
        .await
        .expect("PostgreSQL starts");
    let port = container.get_host_port_ipv4(5432).await.unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres"))
        .await
        .expect("PostgreSQL answers");

    check(PostgresStore::new(pool.clone()), PostgresStore::new(pool)).await;
}

#[tokio::test]
async fn the_mysql_store_passes_the_store_suite() {
    let container = Mysql::default().with_tag("8.4").start().await.expect("MySQL starts");
    let port = container.get_host_port_ipv4(3306).await.unwrap();
    let pool = MySqlPoolOptions::new()
        .max_connections(8)
        .connect(&format!("mysql://root@127.0.0.1:{port}/test"))
        .await
        .expect("MySQL answers");

    check(MySqlStore::new(pool.clone()), MySqlStore::new(pool)).await;
}

#[tokio::test]
async fn the_mysql_store_passes_the_store_suite_on_mariadb() {
    let container = Mariadb::default()
        .with_tag("11.4")
        .start()
        .await
        .expect("MariaDB starts");
    let port = container.get_host_port_ipv4(3306).await.unwrap();
    let pool = MySqlPoolOptions::new()
        .max_connections(8)
        .connect(&format!("mysql://root@127.0.0.1:{port}/test"))
        .await
        .expect("MariaDB answers");

    check(MySqlStore::new(pool.clone()), MySqlStore::new(pool)).await;
}

/// The store suite with the default and with tight limits, the session store suite, the cleanup, and the cleanup of
/// two servers at once.
async fn check<D: Dialect>(store: DatabaseStore<D>, other_server: DatabaseStore<D>) {
    store.create_table().await.unwrap();
    store
        .create_table()
        .await
        .expect("creating the table again changes nothing");
    let limits = DatabaseStoreLimits::default();
    StoreSuite::new(&store)
        .versions_per_page(limits.versions_per_page)
        .pages_per_session(limits.pages_per_session)
        .run()
        .await;
    SessionStoreSuite::new(&store.sessions()).run().await;

    let tight = other_server.table("tight_states").limits(DatabaseStoreLimits {
        pages_per_session: 2,
        versions_per_page: 2,
    });
    tight.create_table().await.unwrap();
    StoreSuite::new(&tight)
        .versions_per_page(2)
        .pages_per_session(2)
        .run()
        .await;

    let store = store.cleanup_batch(2);
    let session = SessionId::generate();
    for instance in 1..=5 {
        let key = StateKey {
            session: session.clone(),
            instance: InstanceId(instance),
            version: 1,
        };
        store
            .save(&key, Bytes::from_static(b"old"), Duration::ZERO)
            .await
            .unwrap();
    }
    let deleted = store.clean_up().await.unwrap().expect("no one else cleans up");
    assert!(
        deleted >= 5,
        "the expired states of the suite and these five: {deleted}"
    );
    assert_eq!(store.clean_up().await.unwrap(), Some(0), "the lease went back");

    let other_server = DatabaseStore::<D>::new(store.pool().clone());
    let (first, second) = tokio::join!(store.clean_up(), other_server.clean_up());
    let rounds = [first.unwrap(), second.unwrap()];
    assert!(rounds.contains(&Some(0)), "{rounds:?}");
}
