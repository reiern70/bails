//! The shop of `shop-sqlite.sql` in a new file, for the tests of the application bails-crudifier wrote for it (#1252).

use shop_admin::access::Rights;
use shop_admin::{audit, connect, views};
use sqlx::sqlite::SqlitePool;

/// The users: Ana, an administrator, and Rita, a reader, of the roles of the project's `admin.toml`.
pub fn rights() -> Rights {
    Rights::new(
        include_str!("../admin.toml"),
        "ana:admin:secret, rita:reader:also secret",
    )
    .unwrap()
}

/// The shop, in a new file named after `name`, with two languages, two films and an actor, and the audit log.
pub async fn shop(name: &str) -> SqlitePool {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    for end in ["", "-journal", "-wal", "-shm"] {
        let _ = std::fs::remove_file(folder.join(format!("{name}.db{end}")));
    }
    let file = folder.join(format!("{name}.db"));
    std::fs::File::create(&file).unwrap();
    let pool = connect(&format!("sqlite://{}", file.display())).unwrap();
    for sql in [
        include_str!("shop-sqlite.sql"),
        "insert into language (name) values ('English'), ('Spanish');
         insert into Film (Title, language_id, rental_rate, dubbed, release_year, shown_at)
            values ('Alien', 1, 2.99, 1, 1979, '20:30:00');
         insert into Film (Title, language_id, rental_rate, in_stock) values ('100% Wolf', 2, 1, 0);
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
