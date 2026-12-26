//! `cargo bails admin` on a MySQL and a MariaDB database (#1253), the small rental shop of `fixtures/shop-mysql.sql`:
//! what the reader reads of it, the project it writes, its drift, its update and its baseline. The project is tested by
//! `mysql-shop/`, which CI runs in the folder `BAILS_CRUDIFIER_MYSQL_PROJECT` names.
#![cfg(feature = "mysql")]

use std::fs;
use std::path::Path;

use bails_crudifier::cli::{Admin, Command, check, parse, run, update};
use bails_crudifier::model::{Action, Column, Database, Engine, Relation, RelationKind};
use bails_crudifier::{ReadOptions, plan, read_schema};
use sqlx::migrate::Migrator;
use sqlx::mysql::{MySqlPool, MySqlPoolOptions};

/// What keeps a container alive.
type Kept = Option<Box<dyn std::any::Any>>;

/// The URL of the server of the tests of MySQL, or of MariaDB if `maria`, and the container that serves it.
async fn server(maria: bool) -> (String, Kept) {
    let variable = if maria {
        "BAILS_CRUDIFIER_MARIADB_URL"
    } else {
        "BAILS_CRUDIFIER_MYSQL_URL"
    };
    if let Ok(url) = std::env::var(variable) {
        return (url, None);
    }
    #[cfg(feature = "containers")]
    {
        use testcontainers_modules::testcontainers::ImageExt;
        use testcontainers_modules::testcontainers::runners::AsyncRunner;

        let (port, container): (u16, Box<dyn std::any::Any>) = if maria {
            let image = testcontainers_modules::mariadb::Mariadb::default().with_tag("11.4");
            let container = image.start().await.expect("MariaDB starts");
            (container.get_host_port_ipv4(3306).await.unwrap(), Box::new(container))
        } else {
            let image = testcontainers_modules::mysql::Mysql::default().with_tag("8.4");
            let container = image.start().await.expect("MySQL starts");
            (container.get_host_port_ipv4(3306).await.unwrap(), Box::new(container))
        };
        (format!("mysql://root@127.0.0.1:{port}/test"), Some(container))
    }
    #[cfg(not(feature = "containers"))]
    panic!("set {variable} to a server, or run with the feature `containers`")
}

async fn connect(url: &str) -> MySqlPool {
    MySqlPoolOptions::new()
        .max_connections(2)
        .connect(url)
        .await
        .expect("the server answers")
}

/// A new database `name` on the server, empty, and its URL.
async fn empty(server: &str, name: &str) -> (String, MySqlPool) {
    let admin = connect(server).await;
    for sql in [
        format!("drop database if exists {name}"),
        format!("create database {name} character set utf8mb4"),
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.as_str()))
            .execute(&admin)
            .await
            .unwrap();
    }
    admin.close().await;
    let mut url = url::Url::parse(server).unwrap();
    url.set_path(name);
    let pool = connect(url.as_str()).await;
    (url.to_string(), pool)
}

/// A new database `name` on the server, holding the shop, and its URL.
async fn shop(server: &str, name: &str) -> (String, MySqlPool) {
    let (url, pool) = empty(server, name).await;
    sqlx::raw_sql(include_str!("fixtures/shop-mysql.sql"))
        .execute(&pool)
        .await
        .expect("the shop is created");
    (url, pool)
}

fn admin(args: &[&str]) -> Admin {
    let args = ["admin"].iter().chain(args).map(|arg| (*arg).to_owned());
    let Ok(Command::Admin(admin)) = parse(args, None) else {
        panic!("the arguments are read")
    };
    *admin
}

fn folder(name: &str) -> std::path::PathBuf {
    let out = std::env::temp_dir().join(format!("bails-crudifier-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out);
    out
}

fn table<'d>(database: &'d Database, name: &str) -> &'d Relation {
    let [schema] = database.schemas.as_slice() else {
        panic!("one schema")
    };
    database
        .relation(schema, name)
        .unwrap_or_else(|| panic!("{name} is read"))
}

fn column<'d>(database: &'d Database, relation: &str, name: &str) -> &'d Column {
    table(database, relation).column(name).expect("the column is read")
}

async fn reads_the_shop(maria: bool) {
    let (server, _container) = server(maria).await;
    let (url, pool) = shop(&server, "crudifier_reader").await;
    let database = read_schema(&pool, &ReadOptions::default()).await.unwrap();
    assert_eq!(database.engine, Engine::MySql);
    assert_eq!(database.schemas, ["crudifier_reader"]);
    let names: Vec<&str> = database.relations.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Note",
            "actor",
            "badge",
            "coupon",
            "film",
            "film_actor",
            "film_list",
            "import_log",
            "language",
            "payment",
            "rating_fee",
            "rental",
            "shelf"
        ]
    );

    let film = table(&database, "film");
    assert_eq!(film.kind, RelationKind::Table);
    assert_eq!(film.comment.as_deref(), Some("A film the shop rents"));
    assert_eq!(film.primary_key.as_ref().unwrap().columns, ["film_id"]);
    assert!(column(&database, "film", "film_id").generated_key);
    assert!(column(&database, "film", "title_length").computed);
    assert_eq!(
        column(&database, "film", "title").comment.as_deref(),
        Some("As the poster has it")
    );
    assert!(!column(&database, "film", "description").not_null);
    assert_eq!(column(&database, "film", "description").default, None);
    assert!(column(&database, "film", "rental_rate").default.is_some());
    let [key] = film.foreign_keys.as_slice() else {
        panic!("{:?}", film.foreign_keys)
    };
    assert_eq!(
        (
            key.name.as_str(),
            key.target_table.as_str(),
            key.on_delete,
            key.on_update
        ),
        ("film_language", "language", Action::Restrict, Action::Cascade)
    );
    let checks: Vec<(&str, &[String])> = film.checks.iter().map(|c| (&*c.name, &*c.columns)).collect();
    assert_eq!(
        checks,
        [
            ("film_free", &["title".to_owned(), "rental_rate".to_owned()][..]),
            ("film_length", &["length".to_owned()][..]),
            ("film_rate", &["rental_rate".to_owned()][..])
        ]
    );
    assert_eq!(
        database.enum_type("crudifier_reader", "film.rating").unwrap().labels,
        ["G", "PG", "PG-13", "R", "NC-17"]
    );
    assert_eq!(
        database
            .enum_type("crudifier_reader", "rating_fee.rating")
            .unwrap()
            .labels,
        ["G", "PG", "it's"]
    );
    let uniques: Vec<&[String]> = table(&database, "actor").uniques.iter().map(|k| &*k.columns).collect();
    assert_eq!(uniques, [["last_name", "first_name"]], "an index of a part is none");
    assert_eq!(table(&database, "payment").kind, RelationKind::PartitionedTable);
    assert_eq!(
        table(&database, "payment").primary_key.as_ref().unwrap().columns,
        ["paid_on", "payment_id"]
    );
    let list = table(&database, "film_list");
    assert_eq!((list.kind, &list.comment), (RelationKind::View, &None));
    assert!(list.columns.iter().all(|c| !c.not_null && c.default.is_none()));
    assert_eq!(column(&database, "Note", "data").data_type.name, "json");
    assert!(table(&database, "Note").checks.is_empty());

    let notes: Vec<String> = plan(&database)
        .notes
        .iter()
        .map(|n| {
            format!(
                "{}.{}: {}",
                n.relation,
                n.column.as_deref().unwrap_or_default(),
                n.message
            )
        })
        .collect();
    assert_eq!(
        notes,
        [
            "badge.photo: shown, not written: blob has no field yet",
            "badge.flags: shown, not written: bit(8) has no field yet",
            "badge.place: shown, not written: point has no field yet",
            "film.special_features: shown, not written: set('Trailers','Commentaries') has no field yet",
            "film.poster: shown, not written: blob has no field yet",
            "import_log.: listed read-only: it has no primary key",
        ]
    );

    // Statistics say which tables are large, and which columns have few values.
    let rows = vec!["('x')"; 300].join(", ");
    for sql in [
        "create table many (id int auto_increment primary key, kind varchar(9), key (kind))".to_owned(),
        format!("insert into many (kind) values {rows}"),
        "update many set kind = 'y' where id > 150".to_owned(),
        "analyze table many".to_owned(),
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.as_str()))
            .execute(&pool)
            .await
            .unwrap();
    }
    let again = connect(&url).await;
    let database = read_schema(&again, &ReadOptions::default()).await.unwrap();
    assert!(table(&database, "many").large);
    assert!(column(&database, "many", "kind").few_values);
    assert!(!column(&database, "many", "id").few_values);

    let other = ReadOptions {
        schemas: vec!["elsewhere".to_owned()],
    };
    let refused = read_schema(&pool, &other).await.unwrap_err().to_string();
    assert!(refused.contains("name \"elsewhere\" in the URL"), "{refused}");
    let nameless = connect(url.trim_end_matches("/crudifier_reader")).await;
    let refused = read_schema(&nameless, &ReadOptions::default()).await.unwrap_err();
    assert!(refused.to_string().contains("names no database"), "{refused}");
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL, or the feature containers"]
async fn the_schema_of_mysql_is_read() {
    reads_the_shop(false).await;
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MARIADB_URL, or the feature containers"]
async fn the_schema_of_mariadb_is_read() {
    reads_the_shop(true).await;
}

async fn writes_checks_and_updates(maria: bool) {
    let (server, _container) = server(maria).await;
    let (url, pool) = shop(&server, "crudifier_writer").await;
    let out = folder(if maria { "mariadb" } else { "mysql" });
    let folder = out.to_string_lossy().into_owned();
    let writing = admin(&["--from", &url, "--out", &folder, "--name", "shop-admin", "--mcp"]);
    run(&writing).await.expect("the project is written");
    let read = |path: &str| fs::read_to_string(out.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    let manifest = read("Cargo.toml");
    assert!(
        manifest.contains("default-features = false, features = [\"mysql\"] }"),
        "{manifest}"
    );
    assert!(!manifest.contains("postgres"), "{manifest}");
    let note = read("crates/shared/src/crudifier_writer/note.rs");
    assert!(note.contains(r#"Table::new("\"Note\"")"#), "{note}");
    assert!(note.contains(r#""\"rank\"""#), "{note}");
    for path in [
        "src/lib.rs",
        "src/mcp.rs",
        "src/mcp/sql.rs",
        "crates/shared/src/audit.rs",
    ] {
        let text = read(path);
        assert!(!text.contains("PgPool") && !text.contains("postgres"), "{path}");
    }

    // The database may have another name where the application runs.
    let (elsewhere, other) = shop(&server, "crudifier_writer_elsewhere").await;
    let mut checking = writing.clone();
    checking.check = true;
    assert_eq!(check(&checking).await.unwrap(), Vec::<String>::new());
    checking.from.clone_from(&elsewhere);
    assert_eq!(check(&checking).await.unwrap(), Vec::<String>::new());
    for sql in [
        "alter table film modify rating enum('G', 'PG')",
        "create table award (award_id int auto_increment primary key, name varchar(20) not null)",
    ] {
        sqlx::raw_sql(sql).execute(&other).await.unwrap();
    }
    assert_eq!(
        check(&checking).await.unwrap(),
        [
            "crudifier_writer.award: new, without pages",
            "crudifier_writer.film: column rating is enum('G','PG'), was enum('G','PG','PG-13','R','NC-17'); \
             the values of column rating changed",
        ]
    );

    let mut updating = writing.clone();
    updating.update = true;
    updating.from = elsewhere;
    updating.options = Default::default();
    let (updated, _notes) = update(&updating).await.expect("the project is updated");
    assert_eq!(updated.conflicts, Vec::<String>::new());
    assert!(
        updated
            .added
            .contains(&"crates/crudifier_writer/src/crudifier_writer/award.rs".to_owned()),
        "{updated:?}"
    );
    assert_eq!(check(&checking).await.unwrap(), Vec::<String>::new());
    pool.close().await;
    fs::remove_dir_all(&out).unwrap();
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL, or the feature containers"]
async fn the_project_of_mysql_is_written_checked_and_updated() {
    writes_checks_and_updates(false).await;
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MARIADB_URL, or the feature containers"]
async fn the_project_of_mariadb_is_written_checked_and_updated() {
    writes_checks_and_updates(true).await;
}

async fn writes_the_baseline(maria: bool) {
    let (server, _container) = server(maria).await;
    let (url, pool) = shop(&server, "crudifier_baseline").await;
    let out = folder(if maria { "baseline-mariadb" } else { "baseline-mysql" });
    let folder = out.to_string_lossy().into_owned();
    let writing = admin(&["--with-migrations", "--from", &url, "--out", &folder, "--name", "shop"]);
    run(&writing).await.expect("the project is written");
    let migrator = Migrator::new(out.join("migrations")).await.unwrap();
    assert_eq!(migrator.iter().count(), 1, "the mark is no migration");
    let baseline = migrator.iter().next().unwrap().sql.as_str();
    assert!(
        !baseline.contains("DEFINER=") && !baseline.contains("DELIMITER"),
        "{baseline}"
    );

    let (_, new) = empty(&server, "crudifier_baseline_new").await;
    migrator
        .run(&new)
        .await
        .expect("the baseline runs on an empty database");
    let mut shop = read_schema(&pool, &ReadOptions::default()).await.unwrap();
    let mut there = read_schema(&new, &ReadOptions::default()).await.unwrap();
    for database in [&mut shop, &mut there] {
        for column in database.relations.iter_mut().flat_map(|r| &mut r.columns) {
            column.few_values = false;
        }
    }
    let there = serde_json::to_string(&there).unwrap();
    let there: Database = serde_json::from_str(&there.replace("crudifier_baseline_new", "crudifier_baseline")).unwrap();
    assert_eq!(there, shop);
    sqlx::query("insert into language (name) values ('English')")
        .execute(&new)
        .await
        .unwrap();
    let refused = sqlx::query("insert into film (title, language_id) values ('refused', 1)")
        .execute(&new)
        .await;
    assert!(
        refused.unwrap_err().to_string().contains("refuses"),
        "its trigger is there"
    );
    migrator.run(&new).await.expect("it is recorded");

    let mark = fs::read_to_string(out.join("migrations/baseline/mark-applied.sql")).unwrap();
    for _ in 0..2 {
        sqlx::raw_sql(sqlx::AssertSqlSafe(mark.as_str()))
            .execute(&pool)
            .await
            .unwrap();
    }
    migrator.run(&pool).await.expect("the baseline is taken as applied");
    fs::remove_dir_all(&out).unwrap();
    let again = run(&writing).await.unwrap_err();
    assert!(again.contains("has migrations of sqlx already"), "{again}");
    assert!(!out.exists(), "nothing is written");
}

#[tokio::test]
#[ignore = "needs mysqldump, and BAILS_CRUDIFIER_MYSQL_URL or the feature containers"]
async fn the_baseline_of_mysql_is_written() {
    writes_the_baseline(false).await;
}

#[tokio::test]
#[ignore = "needs mariadb-dump or mysqldump, and BAILS_CRUDIFIER_MARIADB_URL or the feature containers"]
async fn the_baseline_of_mariadb_is_written() {
    writes_the_baseline(true).await;
}

/// Writes the project CI tests, with its tests, into the folder `BAILS_CRUDIFIER_MYSQL_PROJECT` names.
#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL, or the feature containers"]
async fn the_project_ci_tests_is_written() {
    let Some(out) = std::env::var_os("BAILS_CRUDIFIER_MYSQL_PROJECT") else {
        return;
    };
    let (server, _container) = server(false).await;
    let (url, _pool) = shop(&server, "shop").await;
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"));
    let bails = crates.join("../..").canonicalize().unwrap();
    let out = Path::new(&out);
    run(&admin(&[
        "--from",
        &url,
        "--out",
        &out.to_string_lossy(),
        "--name",
        "shop-admin",
        "--bails-path",
        &bails.to_string_lossy(),
        "--mcp",
    ]))
    .await
    .expect("the project is written");
    fs::create_dir_all(out.join("tests")).unwrap();
    for test in ["shop.rs", "mcp.rs", "common.rs"] {
        fs::copy(crates.join("tests/mysql-shop").join(test), out.join("tests").join(test)).unwrap();
    }
    fs::copy(
        crates.join("tests/fixtures/shop-mysql.sql"),
        out.join("tests/shop-mysql.sql"),
    )
    .unwrap();
}
