//! The shop of `shop-mysql.sql` in a new database of the MySQL or MariaDB server `BAILS_CRUDIFIER_MYSQL_URL` names, for
//! the tests of the application bails-crudifier wrote for it (#1253).

use shop_admin::access::Rights;
use shop_admin::{audit, connect, views};
use sqlx::mysql::MySqlPool;
use sqlx::{AssertSqlSafe, Executor};

/// The users: Ana, an administrator, and Rita, a reader, of the roles of the project's `admin.toml`.
pub fn rights() -> Rights {
    Rights::new(
        include_str!("../admin.toml"),
        "ana:admin:secret, rita:reader:also secret",
    )
    .unwrap()
}

/// The shop, in a new database `name`, with two languages, two films and an actor, and the audit log.
pub async fn shop(name: &str) -> MySqlPool {
    let url = std::env::var("BAILS_CRUDIFIER_MYSQL_URL").expect("BAILS_CRUDIFIER_MYSQL_URL names a server");
    let admin = connect(&url).unwrap();
    for sql in [
        format!("drop database if exists {name}"),
        format!("create database {name} character set utf8mb4"),
    ] {
        admin.execute(AssertSqlSafe(sql)).await.unwrap();
    }
    admin.close().await;
    let (server, _) = url.rsplit_once('/').expect("the URL names a database");
    let pool = connect(&format!("{server}/{name}")).unwrap();
    for sql in [
        include_str!("shop-mysql.sql"),
        "insert into language (name) values ('English'), ('Spanish');
         insert into film (title, language_id, rental_rate, rating, copies, dubbed, weight, release_year, shown_at)
            values ('Alien', 1, 2.99, 'R', 18446744073709551615, b'1', 0.1, 1979, '20:30:00');
         insert into film (title, language_id, rental_rate, rating, in_stock) values ('100% Wolf', 2, 1, 'PG', 0);
         insert into actor (first_name, last_name, email) values ('Ana', 'Lopez', 'ana@example.org');
         insert into shelf values ('A-1', 'Sci-fi'), ('a-1', 'Drama');
         insert into coupon values ('0a1b2c3d-0000-4000-8000-000000000001', 10, 'hidden');",
    ] {
        sqlx::raw_sql(sql).execute(&pool).await.expect("the shop is created");
    }
    audit::create(&pool).await.unwrap();
    audit::create(&pool).await.expect("the log is there already");
    views::create(&pool).await.unwrap();
    views::create(&pool)
        .await
        .expect("the table of the views is there already");
    pool
}
