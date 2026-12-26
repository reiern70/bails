//! `cargo bails admin` on a SQLite database (#1252), the small rental shop of `fixtures/shop-sqlite.sql`: what the reader
//! reads of it, the project it writes, its drift, its update and its baseline. The project is tested by `sqlite-shop/`,
//! which CI runs in the folder `BAILS_CRUDIFIER_SQLITE_PROJECT` names.
#![cfg(feature = "sqlite")]

use std::fs;
use std::path::{Path, PathBuf};

use bails_crudifier::cli::{Admin, Command, check, parse, run, update};
use bails_crudifier::model::{Action, Column, Counted, Database, Engine, Relation, RelationKind};
use bails_crudifier::{ReadOptions, plan, read_schema};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool};

/// A new folder of the test `name`.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("bails-crudifier-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// A new database in the file `file`, empty, and its URL.
async fn empty(file: &Path) -> (String, SqlitePool) {
    let options = SqliteConnectOptions::new().filename(file).create_if_missing(true);
    let pool = SqlitePool::connect_with(options).await.expect("the file is created");
    (format!("sqlite://{}", file.display()), pool)
}

/// A new database in the file `file`, holding the shop, and its URL.
async fn shop(file: &Path) -> (String, SqlitePool) {
    let (url, pool) = empty(file).await;
    sqlx::raw_sql(include_str!("fixtures/shop-sqlite.sql"))
        .execute(&pool)
        .await
        .expect("the shop is created");
    (url, pool)
}

/// A shift whose dates are held as numbers.
const COUNTED: &str = "insert into shift values
    ('2026-12-30 08:00:00', 'Early', 1798646400, 1798713005750, 2461404.5), ('2026-12-29 08:00:00', 'None', 0, null, null);";

fn admin(args: &[&str]) -> Admin {
    let args = ["admin"].iter().chain(args).map(|arg| (*arg).to_owned());
    let Ok(Command::Admin(admin)) = parse(args, None) else {
        panic!("the arguments are read")
    };
    *admin
}

fn table<'d>(database: &'d Database, name: &str) -> &'d Relation {
    database
        .relation(&database.schemas[0], name)
        .unwrap_or_else(|| panic!("{name} is read"))
}

fn column<'d>(database: &'d Database, relation: &str, name: &str) -> &'d Column {
    table(database, relation).column(name).expect("the column is read")
}

#[tokio::test]
async fn the_schema_is_read() {
    let folder = folder("sqlite-reader");
    let (_, pool) = shop(&folder.join("shop.db")).await;
    let database = read_schema(&pool, &ReadOptions::default()).await.unwrap();
    assert_eq!(database.engine, Engine::Sqlite);
    assert_eq!(database.schemas, ["shop"]);
    let names: Vec<&str> = database.relations.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Film",
            "Note",
            "actor",
            "badge",
            "coupon",
            "film_actor",
            "film_list",
            "film_text",
            "import_log",
            "language",
            "member",
            "rental",
            "shelf",
            "shift",
            "shift_note"
        ],
        "no table of SQLite's own, nor a view of what is gone"
    );

    let film = table(&database, "Film");
    assert_eq!(film.primary_key.as_ref().unwrap().columns, ["FilmId"]);
    assert!(column(&database, "Film", "FilmId").generated_key);
    assert!(column(&database, "Film", "title_length").computed);
    assert!(!column(&database, "Film", "description").not_null);
    assert_eq!(
        column(&database, "Film", "rental_rate").default.as_deref(),
        Some("4.99")
    );
    assert_eq!(column(&database, "Film", "Title").data_type.sql, "nvarchar(128)");
    let [key] = film.foreign_keys.as_slice() else {
        panic!("{:?}", film.foreign_keys)
    };
    assert_eq!(
        (key.target_table.as_str(), key.on_delete, key.on_update),
        ("language", Action::Restrict, Action::Cascade)
    );
    assert_eq!(key.target_columns, ["language_id"], "it names no column");
    let checks: Vec<(&str, &[String])> = film.checks.iter().map(|c| (&*c.name, &*c.columns)).collect();
    assert_eq!(
        checks,
        [
            ("film_length", &["length".to_owned()][..]),
            ("film_rate", &["Title".to_owned(), "rental_rate".to_owned()][..])
        ]
    );
    assert!(film.uniques.is_empty(), "an index of an expression is none");
    let uniques: Vec<&[String]> = table(&database, "actor").uniques.iter().map(|k| &*k.columns).collect();
    assert_eq!(
        uniques,
        [
            &["email".to_owned()][..],
            &["last_name".to_owned(), "first_name".to_owned()]
        ],
        "nor a partial one"
    );
    assert!(column(&database, "actor", "actor_id").generated_key);
    let cast = table(&database, "film_actor");
    assert_eq!(cast.primary_key.as_ref().unwrap().columns, ["actor_id", "film_id"]);
    let mut targets: Vec<(&str, &str)> = cast
        .foreign_keys
        .iter()
        .map(|k| (k.target_table.as_str(), k.target_columns[0].as_str()))
        .collect();
    targets.sort_unstable();
    assert_eq!(targets, [("Film", "FilmId"), ("actor", "actor_id")]);
    let code = column(&database, "shelf", "code");
    assert_eq!((code.not_null, code.generated_key), (true, false));
    assert_eq!(table(&database, "film_list").kind, RelationKind::View);
    assert_eq!(table(&database, "film_text").kind, RelationKind::ForeignTable);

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
            "Film.poster: shown, not written: BLOB has no field yet",
            "Note.anything: shown, not written: it declares no type",
            "badge.photo: shown, not written: BLOB has no field yet",
            "import_log.: listed read-only: it has no primary key",
        ]
    );

    sqlx::raw_sql(
        "create table many (id integer primary key, kind text, name text);
         with recursive n(i) as (select 1 union all select i + 1 from n where i < 300)
         insert into many select i, i % 3, 'name ' || i from n;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let database = read_schema(&pool, &ReadOptions::default()).await.unwrap();
    assert!(table(&database, "many").large && !table(&database, "Film").large);
    assert!(column(&database, "many", "kind").few_values);
    assert!(!column(&database, "many", "name").few_values);

    let forms =
        |database: &Database| ["starts", "ends", "paid", "day"].map(|name| column(database, "shift", name).counted);
    assert_eq!(forms(&database), [None; 4]);
    sqlx::raw_sql(COUNTED).execute(&pool).await.unwrap();
    let database = read_schema(&pool, &ReadOptions::default()).await.unwrap();
    let form = [Counted::Seconds, Counted::Milliseconds, Counted::JulianDays].map(Some);
    assert_eq!(forms(&database), [None, form[0], form[1], form[2]]);

    let other = ReadOptions {
        schemas: vec!["elsewhere".to_owned()],
    };
    let refused = read_schema(&pool, &other).await.unwrap_err().to_string();
    assert!(refused.contains("one schema, named as the file, \"shop\""), "{refused}");
    fs::remove_dir_all(&folder).unwrap();
}

#[tokio::test]
async fn the_project_is_written_checked_and_updated() {
    let folder = folder("sqlite-writer");
    let (url, _pool) = shop(&folder.join("shop.db")).await;
    let out = folder.join("out");
    let writing = admin(&[
        "--from",
        &url,
        "--out",
        &out.to_string_lossy(),
        "--name",
        "shop-admin",
        "--mcp",
    ]);
    run(&writing).await.expect("the project is written");
    let read = |path: &str| fs::read_to_string(out.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    let manifest = read("Cargo.toml");
    assert!(
        manifest.contains("default-features = false, features = [\"sqlite\"] }"),
        "{manifest}"
    );
    assert!(!manifest.contains("postgres"), "{manifest}");
    for path in [
        "src/lib.rs",
        "src/mcp.rs",
        "src/mcp/sql.rs",
        "crates/shared/src/audit.rs",
    ] {
        let text = read(path);
        assert!(!text.contains("PgPool") && !text.contains("postgres"), "{path}");
    }
    let note = read("crates/shared/src/shop/note.rs");
    assert!(note.contains(r#""\"order\"""#), "{note}");

    // The file may have another name where the application runs.
    let (elsewhere, other) = shop(&folder.join("copy.sqlite")).await;
    let mut checking = writing.clone();
    checking.check = true;
    assert_eq!(check(&checking).await.unwrap(), Vec::<String>::new());
    checking.from.clone_from(&elsewhere);
    assert_eq!(check(&checking).await.unwrap(), Vec::<String>::new());
    sqlx::raw_sql(
        "alter table actor add column born date;
         create table award (award_id integer primary key, name varchar(20) not null);",
    )
    .execute(&other)
    .await
    .unwrap();
    assert_eq!(
        check(&checking).await.unwrap(),
        ["shop.actor: column born is new", "shop.award: new, without pages"]
    );

    let mut updating = writing.clone();
    updating.update = true;
    updating.from = elsewhere;
    updating.options = Default::default();
    let (updated, _notes) = update(&updating).await.expect("the project is updated");
    assert_eq!(updated.conflicts, Vec::<String>::new());
    assert!(
        updated.added.contains(&"crates/shop/src/shop/award.rs".to_owned()),
        "{updated:?}"
    );
    assert_eq!(check(&checking).await.unwrap(), Vec::<String>::new());
    fs::remove_dir_all(&folder).unwrap();
}

#[tokio::test]
async fn a_column_that_looks_like_a_secret_is_shown_when_it_is_asked_for_and_stays_so() {
    let folder = folder("sqlite-secrets");
    let (url, _pool) = shop(&folder.join("shop.db")).await;
    let out = folder.join("out");
    let to = out.to_string_lossy();
    let mut writing = admin(&["--from", &url, "--out", &to, "--show", "shop.member.password"]);
    let refused = run(&writing).await.unwrap_err();
    assert!(
        refused.contains("\"shop.member.password\" is not a column"),
        "{refused}"
    );
    assert!(!out.exists(), "nothing is written");

    writing.options.shown = vec!["shop.member.api_key".to_owned()];
    let written = run(&writing).await.expect("the project is written");
    let secrets = |notes: &[String]| -> Vec<String> {
        let mut secrets = notes.to_vec();
        secrets.retain(|note| note.contains("secret"));
        secrets
    };
    let hidden = "looks like a secret: the form writes it, and no page shows it; --show";
    assert_eq!(
        secrets(&written.notes),
        [
            format!("shop.coupon.access_token: {hidden} shop.coupon.access_token shows it"),
            format!("shop.member.password_hash: {hidden} shop.member.password_hash shows it"),
        ]
    );
    let member = || fs::read_to_string(out.join("crates/shared/src/shop/member.rs")).unwrap();
    assert!(member().contains(".unlogged([\"password_hash\"])"), "{}", member());
    assert!(member().contains(".sort(\"api_key\", \"api_key\")"), "{}", member());

    let updating = ["--update", "--from", &url, "--out", &to];
    let show = ["--show", "shop.member.password_hash"];
    for asked in [[&updating[..], &show[..]].concat(), updating.to_vec()] {
        let (updated, notes) = update(&admin(&asked)).await.expect("the project is updated");
        assert_eq!(updated.conflicts, Vec::<String>::new());
        assert_eq!(secrets(&notes).len(), 1, "{notes:?}");
        assert!(!member().contains("unlogged"), "{}", member());
    }
    fs::remove_dir_all(&folder).unwrap();
}

#[tokio::test]
async fn a_file_that_is_not_there_is_not_created() {
    let folder = folder("sqlite-missing");
    let file = folder.join("missing.db");
    let url = format!("sqlite://{}?mode=rwc", file.display());
    let refused = run(&admin(&["--from", &url, "--name", "shop"])).await.unwrap_err();
    assert!(refused.contains("cannot open the database"), "{refused}");
    assert!(!file.exists());
    fs::remove_dir_all(&folder).unwrap();
}

#[tokio::test]
async fn the_baseline_is_written() {
    let folder = folder("sqlite-baseline");
    let (url, pool) = shop(&folder.join("shop.db")).await;
    let out = folder.join("out");
    let writing = admin(&[
        "--with-migrations",
        "--from",
        &url,
        "--out",
        &out.to_string_lossy(),
        "--name",
        "shop",
    ]);
    run(&writing).await.expect("the project is written");
    let migrator = Migrator::new(out.join("migrations")).await.unwrap();
    assert_eq!(migrator.iter().count(), 1, "the mark is no migration");

    fs::create_dir(folder.join("new")).unwrap();
    let (_, new) = empty(&folder.join("new/shop.db")).await;
    migrator
        .run(&new)
        .await
        .expect("the baseline runs on an empty database");
    let options = ReadOptions::default();
    assert_eq!(
        read_schema(&new, &options).await.unwrap(),
        read_schema(&pool, &options).await.unwrap()
    );
    sqlx::raw_sql("insert into language (name) values ('English'); insert into film_text values ('a', 'b');")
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
    fs::remove_dir_all(&folder).unwrap();
}

/// A project on the repository moves to crates.io as the changelog says (#1778), and stays there.
#[tokio::test]
async fn an_update_takes_bails_from_crates_io_at_the_generator_s_version() {
    let folder = folder("sqlite-release");
    let (url, _pool) = shop(&folder.join("shop.db")).await;
    let out = folder.join("shop-admin");
    let mut admin = admin(&["--from", &url, "--out", &out.to_string_lossy(), "--bails-rev", "abc"]);
    run(&admin).await.expect("the project is written");
    let manifest = || fs::read_to_string(out.join("Cargo.toml")).unwrap();
    assert!(manifest().contains("bails = { git = \"https://github.com/reiern70/bails\", rev = \"abc\" }\n"));

    let options = out.join(".bails-admin/options.json");
    let mut kept: serde_json::Value = serde_json::from_str(&fs::read_to_string(&options).unwrap()).unwrap();
    kept["bails"] = "Release".into();
    fs::write(&options, kept.to_string()).unwrap();
    admin.update = true;
    for _ in 0..2 {
        update(&admin).await.expect("the project is updated");
        let manifest = manifest();
        assert!(!manifest.contains("git = "), "{manifest}");
        let version = env!("CARGO_PKG_VERSION");
        for name in [
            "antilia-widgets",
            "bails",
            "bails-axum",
            "bails-crudifier",
            "bails-sqlx",
            "bails-test",
        ] {
            let line = format!("\n{name} = {{ version = \"{version}\"");
            assert!(manifest.contains(&line), "{name}: {manifest}");
        }
    }
    fs::remove_dir_all(&folder).unwrap();
}

/// Writes the project CI tests, with its tests, into the folder `BAILS_CRUDIFIER_SQLITE_PROJECT` names.
#[tokio::test]
async fn the_project_ci_tests_is_written() {
    let Some(out) = std::env::var_os("BAILS_CRUDIFIER_SQLITE_PROJECT") else {
        return;
    };
    let folder = folder("sqlite-project");
    let (url, pool) = shop(&folder.join("shop.db")).await;
    sqlx::raw_sql(COUNTED).execute(&pool).await.unwrap();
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
        fs::copy(
            crates.join("tests/sqlite-shop").join(test),
            out.join("tests").join(test),
        )
        .unwrap();
    }
    fs::copy(
        crates.join("tests/fixtures/shop-sqlite.sql"),
        out.join("tests/shop-sqlite.sql"),
    )
    .unwrap();
    fs::remove_dir_all(&folder).unwrap();
}
