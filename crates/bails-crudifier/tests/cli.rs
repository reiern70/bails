//! `cargo bails admin` on the small rental shop of `fixtures/shop.sql`: it writes the project into a folder, and
//! refuses to write over it; `--check` finds no drift, then the table the database changed; `--update` after a
//! migration writes the new table's files and the changed table's anew, and keeps the user's edits; `--with-migrations`
//! writes a baseline sqlx runs on an empty database and takes as applied on the shop's.

use std::fs;

use bails_crudifier::cli::{Command, check, parse, run, update};
use bails_crudifier::{ReadOptions, read_schema};
use sqlx::PgPool;
use sqlx::migrate::Migrator;

#[allow(dead_code)]
mod common;

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL, or the feature containers"]
async fn it_writes_the_shop_s_project_into_a_folder_once() {
    let (url, pool, _container) = common::shop_at("crudifier_cli").await;
    let out = std::env::temp_dir().join(format!("bails-crudifier-cli-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out);
    let args = [
        "bails",
        "admin",
        "--from",
        &url,
        "--out",
        &out.to_string_lossy(),
        "--name",
        "shop-admin",
    ];
    let Ok(Command::Admin(admin)) = parse(args.map(str::to_owned), None) else {
        panic!("the arguments are read")
    };

    let written = run(&admin).await.expect("the project is written");
    assert!(written.files > 5);
    assert!(
        fs::read_to_string(out.join("Cargo.toml"))
            .unwrap()
            .contains("name = \"shop-admin\"")
    );
    assert!(out.join("src/main.rs").exists());

    let mut checked = admin.clone();
    checked.check = true;
    assert_eq!(check(&checked).await.unwrap(), Vec::<String>::new());
    sqlx::raw_sql("alter table language drop column last_update")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        check(&checked).await.unwrap(),
        ["public.language: column last_update is gone"]
    );

    let again = run(&admin).await.unwrap_err();
    assert!(again.contains("already there"), "{again}");

    let mut wrong = admin.clone();
    wrong.from = url.replace("crudifier_cli", "crudifier_cli_missing");
    let refused = run(&wrong).await.unwrap_err();
    assert!(refused.starts_with("cannot reach the database"), "{refused}");
    pool.close().await;
    fs::remove_dir_all(&out).unwrap();
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL, or the feature containers"]
async fn it_updates_the_shop_s_project_after_a_migration_keeping_the_user_s_edits() {
    let (url, pool, _container) = common::shop_at("crudifier_update").await;
    let out = std::env::temp_dir().join(format!("bails-crudifier-update-cli-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out);
    let args = [
        "admin",
        "--from",
        &url,
        "--out",
        &out.to_string_lossy(),
        "--name",
        "shop-admin",
    ];
    let Ok(Command::Admin(admin)) = parse(args.map(str::to_owned), None) else {
        panic!("the arguments are read")
    };
    run(&admin).await.expect("the project is written");
    let actor = out.join("crates/shared/src/public/actor.rs");
    let edited = fs::read_to_string(&actor).unwrap().replace(
        "/// A row of the table \"actor\".",
        "/// A row of the table \"actor\", as the user writes of it.",
    );
    fs::write(&actor, &edited).unwrap();

    sqlx::raw_sql(
        "create table award (award_id serial primary key, name text not null);
         alter table language add column code text;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut updating = admin.clone();
    updating.update = true;
    updating.options = Default::default();
    let (updated, _notes) = update(&updating).await.expect("the project is updated");

    assert!(
        updated.added.contains(&"crates/public/src/public/award.rs".to_owned()),
        "{updated:?}"
    );
    assert!(
        updated
            .replaced
            .contains(&"crates/public/src/public/language.rs".to_owned()),
        "{updated:?}"
    );
    assert!(updated.replaced.contains(&"schema.json".to_owned()), "{updated:?}");
    assert_eq!(updated.conflicts, Vec::<String>::new());
    assert_eq!(fs::read_to_string(&actor).unwrap(), edited, "the user's edit stays");
    assert!(
        fs::read_to_string(out.join("crates/shared/src/public/language.rs"))
            .unwrap()
            .contains("pub code: Option<String>")
    );
    assert!(
        fs::read_to_string(out.join("Cargo.toml"))
            .unwrap()
            .contains("name = \"shop-admin\""),
        "the options it was written with"
    );

    let mut checked = admin.clone();
    checked.check = true;
    assert_eq!(check(&checked).await.unwrap(), Vec::<String>::new());
    pool.close().await;
    fs::remove_dir_all(&out).unwrap();
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL, or the feature containers"]
async fn a_project_of_one_crate_stays_one_until_an_update_is_told_to_split_it() {
    let (url, pool, _container) = common::shop_at("crudifier_split").await;
    let out = std::env::temp_dir().join(format!("bails-crudifier-split-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out);
    let args = [
        "admin",
        "--from",
        &url,
        "--out",
        &out.to_string_lossy(),
        "--name",
        "shop",
    ];
    let Ok(Command::Admin(mut admin)) = parse(args.map(str::to_owned), None) else {
        panic!("the arguments are read")
    };
    admin.options.crates = None;
    run(&admin).await.expect("the project is written");
    // As a generator without the option kept them.
    let options = out.join(".bails-admin/options.json");
    let mut kept: serde_json::Value = serde_json::from_str(&fs::read_to_string(&options).unwrap()).unwrap();
    kept.as_object_mut().unwrap().remove("crates");
    fs::write(&options, kept.to_string()).unwrap();
    let actor = out.join("src/public/actor.rs");
    let edited = fs::read_to_string(&actor).unwrap() + "// The user's.\n";
    fs::write(&actor, &edited).unwrap();

    sqlx::raw_sql("create table award (award_id serial primary key, name text not null)")
        .execute(&pool)
        .await
        .unwrap();
    admin.options = Default::default();
    admin.update = true;
    let (updated, _notes) = update(&admin).await.expect("the project is updated");
    assert!(updated.added.contains(&"src/public/award.rs".to_owned()), "{updated:?}");
    assert_eq!(updated.removed, Vec::<String>::new());
    assert!(!out.join("crates").exists());

    admin.crates = true;
    let (updated, _notes) = update(&admin).await.expect("the project is split");
    assert_eq!(updated.conflicts, Vec::<String>::new());
    assert!(
        updated.removed.contains(&"src/public/award.rs".to_owned()),
        "{updated:?}"
    );
    assert_eq!(
        updated.kept,
        ["src/public/actor.rs: no longer written, changed by you, kept"]
    );
    assert_eq!(fs::read_to_string(&actor).unwrap(), edited);
    for path in ["crates/shared/src/public/actor.rs", "crates/public/src/public/actor.rs"] {
        assert!(out.join(path).exists(), "{path}");
    }

    admin.crates = false;
    let (updated, _notes) = update(&admin).await.expect("the project is updated");
    assert_eq!(
        (updated.added, updated.removed),
        (Vec::new(), Vec::new()),
        "it stays split"
    );
    pool.close().await;
    fs::remove_dir_all(&out).unwrap();
}

#[tokio::test]
#[ignore = "needs pg_dump, and BAILS_CRUDIFIER_PG_URL or the feature containers"]
async fn it_writes_the_baseline_of_the_shop_s_migrations() {
    let (url, pool, _container) = common::shop_at("crudifier_baseline").await;
    let out = std::env::temp_dir().join(format!("bails-crudifier-baseline-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out);
    let folder = out.to_string_lossy();
    let args = [
        "admin",
        "--with-migrations",
        "--from",
        &url,
        "--out",
        &folder,
        "--name",
        "shop",
    ];
    let Ok(Command::Admin(admin)) = parse(args.map(str::to_owned), None) else {
        panic!("the arguments are read")
    };
    run(&admin).await.expect("the project is written");
    let migrator = Migrator::new(out.join("migrations")).await.unwrap();
    assert_eq!(migrator.iter().count(), 1, "the mark is no migration");

    let shop = read_schema(&pool, &ReadOptions::default()).await.unwrap();
    sqlx::raw_sql("drop database if exists crudifier_baseline_new with (force)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql("create database crudifier_baseline_new")
        .execute(&pool)
        .await
        .unwrap();
    let new = PgPool::connect(&url.replace("crudifier_baseline", "crudifier_baseline_new"))
        .await
        .unwrap();
    migrator
        .run(&new)
        .await
        .expect("the baseline runs on an empty database");
    let mut baseline = read_schema(&new, &ReadOptions::default()).await.unwrap();
    // PostgreSQL writes the casts of a list of varchars in another way once its dump is restored. Both are read alike,
    // which a test of the conditions checks.
    let kind = baseline
        .relations
        .iter_mut()
        .flat_map(|r| &mut r.checks)
        .find(|c| c.name == "coupon_kind_check")
        .expect("the coupon's kind is checked");
    assert_eq!(
        kind.definition,
        "CHECK (((kind)::text = ANY (ARRAY[('gift'::character varying)::text, ('sale'::character varying)::text])))"
    );
    kind.definition =
        "CHECK (((kind)::text = ANY ((ARRAY['gift'::character varying, 'sale'::character varying])::text[])))"
            .to_owned();
    assert_eq!(baseline, shop);
    migrator.run(&new).await.expect("it is recorded");
    new.close().await;

    let mark = fs::read_to_string(out.join("migrations/baseline/mark-applied.sql")).unwrap();
    for _ in 0..2 {
        sqlx::raw_sql(sqlx::AssertSqlSafe(mark.as_str()))
            .execute(&pool)
            .await
            .unwrap();
    }
    migrator.run(&pool).await.expect("the baseline is taken as applied");
    let mut checked = admin.clone();
    checked.check = true;
    assert_eq!(check(&checked).await.unwrap(), Vec::<String>::new());

    fs::remove_dir_all(&out).unwrap();
    let again = run(&admin).await.unwrap_err();
    assert!(again.contains("has migrations of sqlx already"), "{again}");
    assert!(!out.exists(), "nothing is written");
    pool.close().await;
}
