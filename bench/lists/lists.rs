//! Times what a user does with a generated list of many rows (#1768), signed in as an administrator, in process. run.sh
//! copies it into the generated project. Each step starts from a page just opened, which is not timed, and runs
//! LISTS_RUNS times; a statement before and after it marks it in PostgreSQL's log, where report.py finds its queries.

use std::time::Instant;

use bails_test::{StatusCode, Tester};
use orders::access::Rights;
use orders::{audit, builder, connect, drift, sign_in, views};

const LIST: &str = "/public/orders";
const REPORT: &str = "/public/order_report";

/// What a step does with the page it starts from.
enum Do {
    /// Opens the page again.
    Open,
    /// An action of the table: a page, a sort, a record to edit.
    Act(&'static str, String),
    /// A search for a text.
    Search(String),
    /// The filters, each a field and its value.
    Filter(Vec<(&'static str, String)>),
    /// The values chosen of a facet.
    Facet(&'static str, &'static str),
    /// The rows grouped by a column.
    Group(&'static str),
}

async fn run(tester: &mut Tester, what: &Do) {
    match what {
        Do::Open => {
            tester.get(&tester.url().to_owned()).await;
        }
        Do::Act(action, key) => {
            tester
                .fire_with("crud:table", "action", &[("action", action), ("key", key)])
                .await;
        }
        Do::Search(text) => {
            let form = tester.form("crud:toolbar:search").fill("text", text);
            form.submit_with("find").await;
        }
        Do::Filter(fields) => {
            let mut form = tester.form("crud:facets:form");
            for (field, value) in fields {
                form = form.fill(&format!("filters:{field}"), value);
            }
            form.submit_with("apply").await;
        }
        Do::Facet(column, value) => {
            let form = tester.form("crud:facets:form");
            form.select_many(&format!("groups:{column}:values"), &[*value])
                .submit_with("apply")
                .await;
        }
        Do::Group(column) => {
            let form = tester.form("crud:groups:form").select("by", column);
            form.submit_with("show").await;
        }
    }
}

#[tokio::test]
async fn the_lists_are_timed() {
    let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let pool = connect(&var("DATABASE_URL")).unwrap();
    let runs: usize = var("LISTS_RUNS").parse().unwrap();
    let only = std::env::var("LISTS_ONLY").unwrap_or_default();
    audit::create(&pool).await.unwrap();
    views::create(&pool).await.unwrap();
    let changed = drift(&pool).await.unwrap();
    assert!(changed.is_empty(), "{changed:?}");
    let rights = Rights::new(include_str!("../admin.toml"), "demo:admin:demo").unwrap();
    let mut tester = Tester::new(builder(&pool, rights, &changed, bails::Mode::Development).build());
    tester.start::<sign_in::Page>(()).await;
    let form = tester.form("sign_in").fill("name", "demo").fill("password", "demo");
    form.submit().await;

    let rows: i64 = sqlx::query_scalar("SELECT max(order_id) FROM orders")
        .fetch_one(&pool)
        .await
        .unwrap();
    // The texts a row in the middle has, which few others hold.
    let rare: String = sqlx::query_scalar("SELECT reference FROM orders WHERE order_id = $1")
        .bind(rows / 2)
        .fetch_one(&pool)
        .await
        .unwrap();
    let middle = || format!("_antilia-page:{}", rows / 40);
    let page = |action: String| Do::Act(Box::leak(action.into_boxed_str()), String::new());
    let sort = |action| Do::Act(action, String::new());
    let steps = [
        (LIST, "first page", Do::Open),
        (LIST, "next page", sort("_bails-next")),
        (LIST, "page 1,000", page("_antilia-page:999".to_owned())),
        (LIST, "the page in the middle", page(middle())),
        (LIST, "last page", sort("_bails-last")),
        (LIST, "sort by placed_at, indexed", sort("_bails-sort:placed_at")),
        (LIST, "sort by amount, no index", sort("_bails-sort:amount")),
        (LIST, "sort by customer_id, indexed", sort("_bails-sort:customer_id")),
        (LIST, "search, one row found", Do::Search(rare.clone())),
        (LIST, "search, 1 of 16 rows found", Do::Search("garage".to_owned())),
        (LIST, "search, nothing found", Do::Search("no such text".to_owned())),
        (
            LIST,
            "filter reference by text",
            Do::Filter(vec![("reference:field:value", rare.clone())]),
        ),
        (
            LIST,
            "one day of placed_at, indexed",
            Do::Filter(vec![
                ("placed_at:field:from", "2020-01-10".to_owned()),
                ("placed_at:field:to", "2020-01-10".to_owned()),
            ]),
        ),
        (
            LIST,
            "a range of amount, no index",
            Do::Filter(vec![
                ("amount:field:from", "100".to_owned()),
                ("amount:field:to", "101".to_owned()),
            ]),
        ),
        (LIST, "status: shipped", Do::Facet("status", "shipped")),
        (LIST, "country: AT", Do::Facet("country", "AT")),
        (LIST, "groups by status", Do::Group("status")),
        (LIST, "groups by customer_id", Do::Group("customer_id")),
        (LIST, "groups by the month of placed_at", Do::Group("placed_at:month")),
        (
            LIST,
            "open a record",
            Do::Act("antilia-crud-edit", (rows / 2).to_string()),
        ),
        (REPORT, "view: first page", Do::Open),
        (REPORT, "view: the page in the middle", page(middle())),
        (REPORT, "view: sort by amount", sort("_bails-sort:amount")),
        (REPORT, "view: search, one row found", Do::Search(rare)),
    ];
    for (path, name, what) in &steps {
        if !name.contains(only.as_str()) {
            continue;
        }
        for _ in 0..runs {
            tester.get(path).await;
            if matches!(what, Do::Group(_)) {
                tester.click("crud:views:groups").await;
            }
            assert_eq!(tester.status(), StatusCode::OK, "{name}");
            mark(&pool, "begin", name).await;
            let start = Instant::now();
            run(&mut tester, what).await;
            let took = start.elapsed();
            mark(&pool, "end", name).await;
            assert_eq!(tester.status(), StatusCode::OK, "{name}");
            println!("step\t{name}\t{:.1}", took.as_secs_f64() * 1000.0);
        }
        // What the list says it shows, so that a step that did nothing is seen.
        let shown = tester.html().split("data-bails-navigation=\"label\"").nth(1);
        let shown = shown.and_then(|rest| rest.split(['>', '<']).nth(1)).unwrap_or("-");
        println!("shown\t{name}\t{shown}");
    }
}

/// Writes a line into PostgreSQL's log.
async fn mark(pool: &sqlx::PgPool, edge: &str, name: &str) {
    let sql = format!("SELECT 'lists {edge}: {name}'");
    sqlx::query(sqlx::AssertSqlSafe(sql)).execute(pool).await.unwrap();
}
