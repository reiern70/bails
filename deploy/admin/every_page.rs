//! Opens the page of every table and view of the sample (#864), signed in as an administrator, and its groups if it has
//! them, and says how long each took. generate.sh copies it into the generated project.

use std::time::Instant;

use bails_test::{StatusCode, Tester};
use sample_admin::access::Rights;
use sample_admin::{TABLES, audit, builder, connect, drift, home, sign_in, views};

#[tokio::test]
async fn every_page_opens() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL names the sample's database");
    let pool = connect(&url).unwrap();
    audit::create(&pool).await.unwrap();
    views::create(&pool).await.unwrap();
    let changed = drift(&pool).await.unwrap();
    assert!(changed.is_empty(), "{changed:?}");
    let rights = Rights::new(include_str!("../admin.toml"), "demo:admin:demo").unwrap();
    let mut tester = Tester::new(builder(&pool, rights, &changed, bails::Mode::Development).build());
    tester.start::<sign_in::Page>(()).await;
    tester
        .form("sign_in")
        .fill("name", "demo")
        .fill("password", "demo")
        .submit()
        .await;
    tester.assert_page::<home::Page>();

    let mut failed = Vec::new();
    for (route, _) in TABLES {
        let start = Instant::now();
        tester.get(route).await;
        println!("{:>5} ms {route}", start.elapsed().as_millis());
        if tester.status() != StatusCode::OK {
            failed.push(*route);
        }
        // Its groups, which only a list of a column to group by has.
        if tester.element("crud:views:groups").is_some() {
            let start = Instant::now();
            tester.click("crud:views:groups").await;
            println!("{:>5} ms {route}, its groups", start.elapsed().as_millis());
            if tester.status() != StatusCode::OK {
                failed.push(*route);
            }
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}
