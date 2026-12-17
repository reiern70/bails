//! `cargo bails admin` on the small rental shop of `fixtures/shop.sql`: it writes the project into a folder, and
//! refuses to write over it; `--check` finds no drift, then the table the database changed.

use std::fs;

use bails_crudifier::cli::{Command, check, parse, run};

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
