//! The admin application bails-crudifier wrote for the small rental shop of `fixtures/shop.sql` (#864), driven with the
//! tester on a new database of the PostgreSQL server `BAILS_CRUDIFIER_PG_URL` names: every page lists its table's rows;
//! a language is added, edited and deleted in the panel's dialogs, and a film added; a film actor, whose key the user writes,
//! is added at that key, opened with its key fields disabled, and deleted (#912); a note, whose names need quotes, added
//! and edited (#910), with its UUID and JSON (#909); a coupon and a rating's fee, keyed by a UUID and by an enum, edited
//! and deleted (#911); a view and a table without a key only listed and searched (#914);
//! a moment written on the clock of the zone the user chose on the home page (#918); a film's language chosen by its
//! name, filtered by, and a link to the language (#868), and a film's rentals a detail of its row, whose new rentals
//! take its key (#931); a visitor sent to sign in, and a user's role, of `admin.toml`, which lets a reader only read,
//! and the audit log of the changes, which only an administrator reads; a table changed since the project was
//! written, which has no pages, and the home page says so; and the style and the language a user chooses, kept for
//! their next session (#981).
//!
//! Not written by the generator: the snapshot's test, kept next to what it tests.

use std::cell::Cell;
use std::marker::PhantomData;
use std::net::SocketAddr;

use antilia_widgets::crud::{DELETE_ACTION, EDIT_ACTION, NEW_ACTION};
use antilia_widgets::table::{ACTION_EVENT, NEXT_PAGE_ACTION, SELECT_ACTION, SORT_ACTION_PREFIX};
use axum::http::HeaderName;
use axum::http::header::FORWARDED;
use bails::app::PeerAddress;
use bails::https::Https;
use bails::{Component, ComponentPath, DataPage, Loaded, Mode, PageContext};
use bails_test::{StatusCode, Tester};
use shop_admin::access::Rights;
use shop_admin::{audit, builder, connect, home, public, sales, sign_in, views};
use sqlx::postgres::PgPool;
use sqlx::{AssertSqlSafe, Executor, Row};

/// The users: Ana, an administrator, and Rita, a reader, of the roles of the project's `admin.toml`.
fn rights() -> Rights {
    Rights::new(include_str!("../admin.toml"), "ana:admin:secret, rita:reader:also secret").unwrap()
}

/// Signs `name` in with `password` on the sign-in page.
async fn sign_in_as(tester: &mut Tester, name: &str, password: &str) {
    tester.start::<sign_in::Page>(()).await;
    tester
        .form("sign_in")
        .fill("name", name)
        .fill("password", password)
        .submit()
        .await;
}

/// The shop, in a new database `name` of the server, with a language, a film and an actor; and a tester of the
/// application on it, Ana signed in.
async fn shop(name: &str) -> (Tester, PgPool) {
    let (mut tester, pool) = anonymous_shop(name).await;
    sign_in_as(&mut tester, "ana", "secret").await;
    tester.assert_page::<home::Page>();
    (tester, pool)
}

/// The shop, and a tester of the application on it, nobody signed in.
async fn anonymous_shop(name: &str) -> (Tester, PgPool) {
    let url = std::env::var("BAILS_CRUDIFIER_PG_URL").expect("BAILS_CRUDIFIER_PG_URL names a PostgreSQL server");
    let admin = connect(&url).unwrap();
    admin
        .execute(AssertSqlSafe(format!("drop database if exists {name} with (force)")))
        .await
        .unwrap();
    admin.execute(AssertSqlSafe(format!("create database {name}"))).await.unwrap();
    admin.close().await;

    let (server, _) = url.rsplit_once('/').expect("the URL names a database");
    let pool = connect(&format!("{server}/{name}")).unwrap();
    sqlx::raw_sql(include_str!("../../../fixtures/shop.sql"))
        .execute(&pool)
        .await
        .expect("the shop is created");
    sqlx::raw_sql(
        "insert into language (name) values ('English');
         insert into film (title, language_id, rental_rate, rating) values ('Alien', 1, 2.99, 'R');
         insert into actor (first_name, last_name, email) values ('Ana', 'Lopez', 'ana@example.org');",
    )
    .execute(&pool)
    .await
    .unwrap();
    audit::create(&pool).await.unwrap();
    views::create(&pool).await.unwrap();
    views::create(&pool).await.expect("the table of the views is there already");
    let tester = Tester::new(builder(&pool, rights(), &[], Mode::Development).build());
    (tester, pool)
}

/// The rows `sql` reads, each its first column as text.
async fn texts(pool: &PgPool, sql: &str) -> Vec<String> {
    sqlx::query(AssertSqlSafe(sql))
        .fetch_all(pool)
        .await
        .unwrap()
        .iter()
        .map(|row| row.get(0))
        .collect()
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn every_page_lists_its_rows() {
    let (mut tester, _pool) = shop("crudifier_shop_pages").await;
    tester.start::<shop_admin::home::Page>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("href=\"/public/film\"");
    tester
        .start::<public::film::Page>(public::film::Opened::default())
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(">Alien<")
        .assert_contains(">2.99<");
    tester
        .start::<public::actor::Page>(public::actor::Opened::default())
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(">ana@example.org<");
    tester
        .start::<public::language::Page>(public::language::Opened::default())
        .await;
    tester.assert_status(StatusCode::OK).assert_contains(">English");
    tester
        .start::<public::film_actor::Page>(public::film_actor::Opened::default())
        .await;
    tester.assert_status(StatusCode::OK);
    tester
        .start::<sales::rental::Page>(sales::rental::Opened::default())
        .await;
    tester.assert_status(StatusCode::OK);
    tester
        .start::<sales::payment::Page>(sales::payment::Opened::default())
        .await;
    tester.assert_status(StatusCode::OK);
    tester
        .start::<sales::refund::Page>(sales::refund::Opened::default())
        .await;
    tester.assert_status(StatusCode::OK);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_language_is_added_edited_and_deleted() {
    let (mut tester, pool) = shop("crudifier_shop_language").await;
    tester
        .start::<public::language::Page>(public::language::Opened::default())
        .await;

    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Spanish")
        .fill("fields:last_update", "2026-12-31T14:30")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(
            &pool,
            "select concat_ws(' ', trim(name), to_char(last_update at time zone 'UTC', 'YYYY-MM-DD HH24:MI')) \
             from language order by language_id"
        )
        .await[1..],
        ["Spanish 2026-12-31 14:30"]
    );

    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", EDIT_ACTION), ("key", "2")])
        .await;
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Español")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, "select trim(name) from language order by language_id").await,
        ["English", "Español"]
    );

    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", DELETE_ACTION), ("key", "2")])
        .await;
    tester.form("crud:delete:confirm").submit_with("yes").await;
    assert_eq!(texts(&pool, "select trim(name) from language").await, ["English"]);

    // A film refers to it (#1531).
    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", DELETE_ACTION), ("key", "1")])
        .await;
    tester.form("crud:delete:confirm").submit_with("yes").await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("The database refused to delete this record");
    assert_eq!(texts(&pool, "select trim(name) from language").await, ["English"]);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_moment_is_written_on_the_clock_of_the_zone_the_user_chose() {
    let (mut tester, pool) = shop("crudifier_shop_zone").await;
    tester.start::<shop_admin::home::Page>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("<option value=\"UTC\" selected");
    tester.form("settings").select("zone", "Europe/Madrid").submit().await;
    tester.start::<shop_admin::home::Page>(()).await;
    tester.assert_contains("<option value=\"Europe/Madrid\" selected");

    tester
        .start::<public::language::Page>(public::language::Opened::default())
        .await;
    tester.click("crud:toolbar:new").await;
    tester.assert_contains(">Europe/Madrid<");
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Spanish")
        .fill("fields:last_update", "2026-12-31T14:30")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(
            &pool,
            "select to_char(last_update at time zone 'UTC', 'YYYY-MM-DD HH24:MI') from language where trim(name) = 'Spanish'"
        )
        .await,
        ["2026-12-31 13:30"]
    );
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_film_is_added_with_its_rating_and_amount() {
    let (mut tester, pool) = shop("crudifier_shop_film").await;
    tester
        .start::<public::film::Page>(public::film::Opened::default())
        .await;

    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:title", "Coco")
        .fill("fields:language_id", "1")
        .fill("fields:rental_rate", "3.50")
        .fill("fields:release_year", "2017")
        .select("fields:rating", "PG")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(
            &pool,
            "select concat_ws(' ', title, rental_rate, rating, release_year) from film order by film_id"
        )
        .await,
        ["Alien 2.99 R", "Coco 3.50 PG 2017"]
    );
}

/// Told at the fields of the constraint's columns, without the database's own text (#1762).
#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn what_a_constraint_refuses_is_said_at_its_fields() {
    let (mut tester, pool) = shop("crudifier_shop_refused").await;
    let there = "select concat(last_name, ' ', first_name) from actor order by actor_id";
    let actors = texts(&pool, there).await;
    sqlx::raw_sql("insert into actor (first_name, last_name) values ('Sigourney', 'Once')")
        .execute(&pool)
        .await
        .unwrap();
    tester
        .start::<public::actor::Page>(public::actor::Opened::default())
        .await;
    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:first_name", "Sigourney")
        .fill("fields:last_name", "Once")
        .submit_with("save")
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("Another record already has a value that has to be unique")
        .assert_not_contains("actor_name_key")
        .assert_attribute("crud:edit:form:fields:first_name", "aria-invalid", "true")
        .assert_attribute("crud:edit:form:fields:last_name", "aria-invalid", "true")
        .assert_no_attribute("crud:edit:form:fields:email", "aria-invalid");
    assert_eq!(texts(&pool, there).await.len(), actors.len() + 1);

    tester
        .start::<public::film::Page>(public::film::Opened::default())
        .await;
    tester.click("crud:toolbar:new").await;
    for (title, field, value, told) in [
        ("Free", "rental_rate", "0", "The database does not accept this value"),
        // What the form refuses, from the checks and the sizes of the columns.
        ("Rate", "rental_rate", "-1", "must be at least 0"),
        ("Rate", "rental_rate", "1.234", "takes at most 2 digits before"),
        ("Rate", "length", "0", "must be at least 1"),
        ("Rate", "release_year", "1900", "must be between 1901 and 2155"),
    ] {
        tester
            .form("crud:edit:form")
            .fill("fields:title", title)
            .fill("fields:language_id", "1")
            .fill("fields:rental_rate", "1")
            .fill("fields:length", "90")
            .fill("fields:release_year", "2017")
            .fill(&format!("fields:{field}"), value)
            .submit_with("save")
            .await;
        tester.assert_contains(told).assert_attribute(
            &format!("crud:edit:form:fields:{field}"),
            "aria-invalid",
            "true",
        );
    }

    tester
        .start::<public::film_actor::Page>(public::film_actor::Opened::default())
        .await;
    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:actor_id", "1")
        .fill("fields:film_id", "99")
        .submit_with("save")
        .await;
    tester
        .assert_contains("The record this one refers to is not there")
        .assert_attribute("crud:edit:form:fields:film_id", "aria-invalid", "true")
        .assert_no_attribute("crud:edit:form:fields:actor_id", "aria-invalid");
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_film_actor_is_added_at_the_key_the_user_writes_and_deleted_by_it() {
    let (mut tester, pool) = shop("crudifier_shop_film_actor").await;
    tester
        .start::<public::film_actor::Page>(public::film_actor::Opened::default())
        .await;

    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:actor_id", "1")
        .fill("fields:film_id", "1")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, "select concat(actor_id, ',', film_id) from film_actor").await,
        ["1,1"]
    );
    tester.assert_contains("data-key=\"1,1\"");

    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", EDIT_ACTION), ("key", "1,1")])
        .await;
    tester
        .assert_attribute("crud:edit:form:fields:actor_id", "disabled", "")
        .assert_attribute("crud:edit:form:fields:film_id", "disabled", "");
    tester.click("crud:edit:form:cancel").await;

    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", DELETE_ACTION), ("key", "1,1")])
        .await;
    tester.form("crud:delete:confirm").submit_with("yes").await;
    assert!(
        texts(&pool, "select concat(actor_id, ',', film_id) from film_actor")
            .await
            .is_empty()
    );
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_coupon_is_edited_and_deleted_by_its_uuid() {
    let (mut tester, pool) = shop("crudifier_shop_coupon").await;
    let key = "0a1b2c3d-0000-4000-8000-000000000001";
    sqlx::raw_sql(AssertSqlSafe(format!("insert into sales.coupon values ('{key}', 10)")))
        .execute(&pool)
        .await
        .unwrap();
    tester
        .start::<sales::coupon::Page>(sales::coupon::Opened::default())
        .await;
    tester.assert_contains(&format!("data-key=\"{key}\""));

    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", EDIT_ACTION), ("key", key)])
        .await;
    tester
        .form("crud:edit:form")
        .fill("fields:kind", "loan")
        .submit_with("save")
        .await;
    tester
        .assert_contains("must be one of these: gift, sale.")
        .assert_attribute("crud:edit:form:fields:kind", "aria-invalid", "true");
    tester
        .form("crud:edit:form")
        .fill("fields:kind", "sale")
        .fill("fields:percent", "25")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, "select concat(coupon_id, ' ', percent) from sales.coupon").await,
        [format!("{key} 25")]
    );

    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", DELETE_ACTION), ("key", key)])
        .await;
    tester.form("crud:delete:confirm").submit_with("yes").await;
    assert!(
        texts(&pool, "select coupon_id::text from sales.coupon")
            .await
            .is_empty()
    );
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_rating_fee_is_edited_and_deleted_by_its_enum() {
    let (mut tester, pool) = shop("crudifier_shop_rating_fee").await;
    sqlx::raw_sql("insert into rating_fee values ('PG-13', 1.50), ('R', 2.00)")
        .execute(&pool)
        .await
        .unwrap();
    tester
        .start::<public::rating_fee::Page>(public::rating_fee::Opened::default())
        .await;
    tester.assert_contains("data-key=\"PG-13\"");

    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", EDIT_ACTION), ("key", "PG-13")])
        .await;
    tester
        .form("crud:edit:form")
        .fill("fields:fee", "1.75")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, "select concat(rating, ' ', fee) from rating_fee order by rating").await,
        ["PG-13 1.75", "R 2.00"]
    );

    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", DELETE_ACTION), ("key", "R")])
        .await;
    tester.form("crud:delete:confirm").submit_with("yes").await;
    assert_eq!(texts(&pool, "select rating::text from rating_fee").await, ["PG-13"]);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_note_whose_names_need_quotes_is_added_and_edited() {
    let (mut tester, pool) = shop("crudifier_shop_note").await;
    tester.start::<sales::note::Page>(sales::note::Opened::default()).await;
    tester.assert_status(StatusCode::OK);

    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:text", "Call back")
        .fill("fields:order", "3")
        .fill("fields:reference", "67E55044-10B1-426F-9247-BB680E5FE0C8")
        .fill("fields:data", r#"{"calls": [1, 2]}"#)
        .submit_with("save")
        .await;
    let read = r#"select concat_ws(' ', "Text" || ':' || "order", reference, data) from sales."Note" order by id"#;
    assert_eq!(
        texts(&pool, read).await,
        [r#"Call back:3 67e55044-10b1-426f-9247-bb680e5fe0c8 {"calls": [1, 2]}"#]
    );

    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", EDIT_ACTION), ("key", "1")])
        .await;
    tester
        .form("crud:edit:form")
        .fill("fields:text", "Called")
        .fill("fields:data", "{\"calls\": [1, 2")
        .submit_with("save")
        .await;
    tester.assert_contains("must be JSON, which it stops being at line 1");
    assert_eq!(
        texts(&pool, read).await,
        [r#"Call back:3 67e55044-10b1-426f-9247-bb680e5fe0c8 {"calls": [1, 2]}"#],
        "a document that is not JSON is refused"
    );
    tester
        .form("crud:edit:form")
        .fill("fields:text", "Called")
        .fill("fields:data", "null")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, read).await,
        ["Called:3 67e55044-10b1-426f-9247-bb680e5fe0c8 null"]
    );
    tester.start::<sales::note::Page>(sales::note::Opened::default()).await;
    tester.assert_contains(">Called<");
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_view_and_a_table_without_a_key_are_only_listed() {
    let (mut tester, pool) = shop("crudifier_shop_lists").await;
    sqlx::raw_sql(
        "insert into sales.import_log (line) values ('started'), ('stopped'), ('started');
         refresh materialized view sales.revenue;",
    )
    .execute(&pool)
    .await
    .unwrap();

    tester.start::<public::film_list::Page>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(">Alien<")
        .assert_not_contains(NEW_ACTION)
        .assert_not_contains(EDIT_ACTION)
        .assert_not_contains(DELETE_ACTION);
    tester.start::<sales::revenue::Page>(()).await;
    tester.assert_status(StatusCode::OK);

    tester.start::<sales::import_log::Page>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(">started<")
        .assert_contains(">stopped<");
    tester
        .form("crud:toolbar:search")
        .fill("text", "sto")
        .submit_with("find")
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(">stopped<")
        .assert_not_contains(">started<");
    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", EDIT_ACTION), ("key", "1")])
        .await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}

/// The token of the page's state, which the URL of an auto-complete's choices takes.
fn state(tester: &Tester) -> String {
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let html = tester.html();
    let start = html.find(META).expect("the page has its state") + META.len();
    let end = start + html[start..].find('"').expect("the meta element ends");
    html[start..end].to_owned()
}

/// What the auto-complete at `path` answers for `term`.
async fn choices(tester: &mut Tester, path: &str, term: &str) -> String {
    let url = tester
        .element(path)
        .expect("the auto-complete is there")
        .attribute("data-url")
        .expect("the wrapper has the URL of its choices")
        .to_owned();
    let state = state(tester);
    tester
        .fetch_url(format!("{url}&term={term}&s={state}"))
        .await
        .text()
        .to_owned()
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_film_s_language_is_chosen_by_its_name_filtered_by_and_a_link_to_it() {
    let (mut tester, pool) = shop("crudifier_shop_refers").await;
    sqlx::raw_sql(
        "insert into language (name) values ('Spanish');
         insert into film (title, language_id, rental_rate) values ('Coco', 2, 3.50);",
    )
    .execute(&pool)
    .await
    .unwrap();
    tester
        .start::<public::film::Page>(public::film::Opened::default())
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(">English</a>")
        .assert_contains(">Spanish</a>");

    tester
        .form("crud:facets:form")
        .select_many("groups:language_id:values", &["2"])
        .submit_with("apply")
        .await;
    tester.assert_contains(">Coco<").assert_not_contains(">Alien<");
    tester
        .form("crud:facets:form")
        .select_many("groups:language_id:values", &[])
        .submit_with("apply")
        .await;
    tester.assert_contains(">Alien<");

    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", EDIT_ACTION), ("key", "1")])
        .await;
    assert_eq!(
        choices(&mut tester, "crud:edit:form:fields:language_id", "span").await,
        r#"[{"id":"2","label":"Spanish"}]"#
    );
    tester
        .form("crud:edit:form")
        .fill("fields:language_id", "2")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, "select title || ' ' || language_id from film order by film_id").await,
        ["Alien 2", "Coco 2"]
    );

    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", "language_id"), ("key", "1")])
        .await;
    assert!(tester.url().contains("/public/language?open=2"), "{}", tester.url());
    tester.assert_contains("value=\"Spanish");
}

/// The rentals of two films, and the page that lists them.
async fn rentals(tester: &mut Tester, pool: &PgPool) {
    sqlx::raw_sql(
        "insert into film (title, language_id, rental_rate) values ('Coco', 1, 3.50);
         insert into sales.rental (film_id, rented_at) values (1, '2026-01-02 10:00+00'), (2, '2026-01-03 10:00+00');",
    )
    .execute(pool)
    .await
    .unwrap();
    tester
        .start::<sales::rental::Page>(sales::rental::Opened::default())
        .await;
    tester.assert_status(StatusCode::OK);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn the_rentals_are_narrowed_to_films_picked_in_a_dialog_with_its_own_facets() {
    let (mut tester, pool) = shop("crudifier_shop_picker").await;
    rentals(&mut tester, &pool).await;
    tester.assert_contains(">Alien</a>").assert_contains(">Coco</a>");

    tester
        .form("crud:facets:form")
        .submit_with("groups:film_id:pick")
        .await;
    tester.assert_status(StatusCode::OK).assert_updated("picker0:pick");
    tester.reload().await;
    tester
        .form("picker0:pick:list:facets:form")
        .select_many("groups:rating:values", &["R"])
        .submit_with("apply")
        .await;
    tester.assert_status(StatusCode::OK);
    tester
        .fire_with(
            "picker0:pick:list:table",
            ACTION_EVENT,
            &[("action", SELECT_ACTION), ("key", "1")],
        )
        .await;
    tester.click("picker0:pick:confirm").await;
    tester.assert_status(StatusCode::OK);
    tester.reload().await;
    tester
        .assert_text("crud:chips:chip:0:text", "Alien")
        .assert_contains(">Alien</a>")
        .assert_not_contains(">Coco</a>");
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_user_who_may_not_read_films_sees_their_keys_and_no_title_anywhere() {
    let roles = "[roles.desk]\n\"sales.rental\" = [\"read\", \"edit\"]";
    let (_, pool) = anonymous_shop("crudifier_shop_no_picker").await;
    let rights = Rights::new(roles, "dan:desk:secret").unwrap();
    let mut tester = Tester::new(builder(&pool, rights, &[], Mode::Development).build());
    sign_in_as(&mut tester, "dan", "secret").await;
    rentals(&mut tester, &pool).await;
    let no_titles = |tester: &mut Tester| {
        tester.assert_not_contains("Alien").assert_not_contains("Coco");
    };
    tester.assert_contains(">1</a>").assert_contains(">2</a>");
    no_titles(&mut tester);
    assert!(tester.element("picker0").is_none(), "no picker");
    tester
        .form("crud:facets:form")
        .select_many("groups:film_id:values", &["2"])
        .submit_with("apply")
        .await;
    tester.assert_contains(">2</a>").assert_not_contains(">1</a>");
    no_titles(&mut tester);

    // The form shows the key, finds a film by it alone, and saves it.
    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", EDIT_ACTION), ("key", "2")])
        .await;
    tester.assert_status(StatusCode::OK);
    no_titles(&mut tester);
    let film = "crud:edit:form:fields:film_id";
    assert_eq!(choices(&mut tester, film, "ali").await, "[]");
    assert_eq!(choices(&mut tester, film, "1").await, r#"[{"id":"1","label":"1"}]"#);
    tester
        .form("crud:edit:form")
        .fill("fields:film_id", "1")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, "select film_id::text from sales.rental order by rental_id").await,
        ["1", "1"]
    );

    // The page of a film's rentals is headed by its key.
    tester
        .start::<sales::rental::by_film_id::Page>(sales::rental::by_film_id::Opened::of(&1))
        .await;
    tester.assert_status(StatusCode::OK).assert_text("master", "1");
    no_titles(&mut tester);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn the_lists_send_their_rows_as_json_with_the_texts_their_cells_show() {
    let (mut tester, _pool) = shop("crudifier_shop_json").await;
    tester
        .start::<public::film::Page>(public::film::Opened::default())
        .await;
    tester.assert_status(StatusCode::OK).assert_contains(">2.99<");
    let html = tester.html();
    let between = |start: &str| {
        let at = html.find(start).unwrap_or_else(|| panic!("no {start}")) + start.len();
        html[at..at + html[at..].find('"').unwrap()].replace("&amp;", "&")
    };
    let url = between("data-dt-rows=\"");
    let state = between("<meta name=\"bails-state\" content=\"");
    let separator = if url.contains('?') { '&' } else { '?' };
    let fetched = tester
        .fetch_url(format!("{url}{separator}s={state}&first=0&count=5"))
        .await;
    assert_eq!(fetched.status(), StatusCode::OK);
    let answer: serde_json::Value = fetched.json();
    assert_eq!(answer["rows"][0]["data"]["title"], "Alien");
    assert_eq!(answer["rows"][0]["data"]["$shown"]["rental_rate"], "2.99");
}

/// The files the exports of the page's list download, CSV and Excel: the text of the first; the second is a workbook.
async fn exported(tester: &mut Tester, name: &str) -> String {
    let mut files = Vec::new();
    for format in ["xlsx", "csv"] {
        let action = format!("_antilia-export-{format}");
        tester
            .fire_with("crud:table", ACTION_EVENT, &[("action", &action)])
            .await;
        let file = tester.downloaded().expect("the export downloads its file");
        assert_eq!(file.status(), StatusCode::OK);
        assert_eq!(file.file_name(), Some(format!("{name}.{format}")));
        files.push(file.bytes().to_vec());
    }
    assert!(files[0].starts_with(b"PK"), "a workbook");
    String::from_utf8(files.remove(1)).unwrap()
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn every_list_exports_the_rows_its_search_and_filters_keep_in_its_sort() {
    let (mut tester, pool) = shop("crudifier_shop_export").await;
    rentals(&mut tester, &pool).await;
    sqlx::raw_sql(
        "insert into film (title, language_id, rental_rate) values ('Alien 3', 1, 1.50);
         insert into sales.import_log (line) values ('started'), ('stopped'), ('=1+1');
         insert into sales.payment (payment_id, amount, paid_at) values (1, 7.25, '2026-01-02 10:00+00');
         refresh materialized view sales.revenue;",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        exported(&mut tester, "rental").await,
        "\"Rental id\",\"Film id\",\"Rented at\",\"Returned at\"\r\n\
         \"1\",\"Alien\",\"2026-01-02T10:00:00\",\"\"\r\n\
         \"2\",\"Coco\",\"2026-01-03T10:00:00\",\"\"\r\n"
    );

    tester
        .start::<public::film::Page>(public::film::Opened::default())
        .await;
    tester
        .form("crud:toolbar:search")
        .fill("text", "alien")
        .submit_with("find")
        .await;
    let sort = format!("{SORT_ACTION_PREFIX}rental_rate");
    tester.fire_with("crud:table", ACTION_EVENT, &[("action", &sort)]).await;
    let csv = exported(&mut tester, "film").await;
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines.len(), 3, "{csv}");
    assert!(lines[1].contains("\"Alien 3\"") && lines[1].contains("\"1.5\""), "{csv}");
    assert!(lines[2].contains("\"Alien\"") && lines[2].contains("\"2.99\""), "{csv}");
    assert!(lines[2].contains("\"English\"") && lines[2].contains("\"R\""), "{csv}");
    tester
        .form("crud:facets:form")
        .select_many("groups:rating:values", &["R"])
        .submit_with("apply")
        .await;
    let csv = exported(&mut tester, "film").await;
    assert!(csv.contains("\"Alien\"") && !csv.contains("\"Alien 3\""), "{csv}");

    // A view, a materialized one, and a table without a key.
    tester.start::<public::film_list::Page>(()).await;
    let csv = exported(&mut tester, "film_list").await;
    assert!(csv.contains("\"Coco\""), "{csv}");
    tester.start::<sales::revenue::Page>(()).await;
    let csv = exported(&mut tester, "revenue").await;
    assert!(csv.contains("\"2026-01-01T00:00:00\",\"7.25\""), "{csv}");
    tester.start::<sales::import_log::Page>(()).await;
    let csv = exported(&mut tester, "import_log").await;
    assert!(csv.contains("\"started\"") && csv.contains("\"'=1+1\""), "{csv}");
    tester
        .form("crud:toolbar:search")
        .fill("text", "sto")
        .submit_with("find")
        .await;
    let csv = exported(&mut tester, "import_log").await;
    assert!(csv.contains("\"stopped\"") && !csv.contains("\"started\""), "{csv}");

    // The rentals of a film.
    tester
        .start::<sales::rental::by_film_id::Page>(sales::rental::by_film_id::Opened::of(&2))
        .await;
    let csv = exported(&mut tester, "rental").await;
    assert!(csv.contains("\"Coco\"") && !csv.contains("\"Alien\""), "{csv}");
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn an_export_needs_the_right_to_read_its_table_and_shows_the_keys_of_those_the_user_may_not_read() {
    let roles = "[roles.desk]\n\"sales.rental\" = [\"read\"]";
    let (_, pool) = anonymous_shop("crudifier_shop_export_rights").await;
    let rights = Rights::new(roles, "dan:desk:secret").unwrap();
    let mut tester = Tester::new(builder(&pool, rights, &[], Mode::Development).build());
    sign_in_as(&mut tester, "dan", "secret").await;
    rentals(&mut tester, &pool).await;
    let csv = exported(&mut tester, "rental").await;
    assert!(csv.contains("\"1\",\"1\",") && csv.contains("\"2\",\"2\","), "{csv}");
    assert!(!csv.contains("Alien") && !csv.contains("Coco"), "{csv}");

    // The link of the export, before and after the role loses its right.
    tester
        .start::<sales::rental::Page>(sales::rental::Opened::default())
        .await;
    let html = tester.html();
    let link = &html[html.find("ant-data-table-export-csv").expect("the page links to its export")..];
    let href = &link[link.find("href=\"").unwrap() + "href=\"".len()..];
    let url = href[..href.find('"').unwrap()].replace("&amp;", "&");
    assert_eq!(tester.fetch_url(url.clone()).await.status(), StatusCode::OK);
    let fewer = "[roles.desk]\n\"public.actor\" = [\"read\"]";
    let mut tester = tester.with_extension(Rights::new(fewer, "dan:desk:secret").unwrap());
    let refused = tester.fetch_url(url).await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    assert!(!refused.text().contains("2026-01-02"));
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_film_s_rentals_are_a_detail_of_its_row_whose_new_rentals_take_its_key() {
    let (mut tester, pool) = shop("crudifier_shop_details").await;
    sqlx::raw_sql(
        "insert into film (title, language_id, rental_rate) values ('Coco', 1, 3.50);
         insert into sales.rental (film_id, rented_at) values (1, '2026-12-01T10:00Z'), (2, '2026-12-24T18:00Z');",
    )
    .execute(&pool)
    .await
    .unwrap();
    tester
        .start::<public::film::Page>(public::film::Opened::default())
        .await;
    tester
        .fire_with(
            "crud:table",
            ACTION_EVENT,
            &[("action", "sales-rental-film_id"), ("key", "2")],
        )
        .await;
    assert!(
        tester.url().contains("/sales/rental/film_id?of=2"),
        "{}",
        tester.url()
    );
    tester
        .assert_contains(">Coco</h2>")
        .assert_contains(">Coco</a>")
        .assert_not_contains(">Alien</a>");

    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:rented_at", "2026-12-31T20:00")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, "select film_id::text from sales.rental order by rental_id").await,
        ["1", "2", "2"]
    );

    // A film that is not there shows no rentals.
    tester
        .start::<sales::rental::by_film_id::Page>(sales::rental::by_film_id::Opened::of(&9))
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_not_contains(">Coco</a>")
        .assert_not_contains(">Alien</a>");
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_visitor_signs_in_and_goes_on_to_the_page_asked() {
    let (mut tester, _pool) = anonymous_shop("crudifier_shop_sign_in").await;
    tester
        .start::<public::actor::Page>(public::actor::Opened::default())
        .await;
    tester.assert_page::<sign_in::Page>();

    tester
        .form("sign_in")
        .fill("name", "ana")
        .fill("password", "wrong")
        .submit()
        .await;
    tester
        .assert_page::<sign_in::Page>()
        .assert_contains("The name or the password is wrong.");

    tester
        .form("sign_in")
        .fill("name", "ana")
        .fill("password", "secret")
        .submit()
        .await;
    tester.assert_page::<public::actor::Page>().assert_contains(">Ana<");

    tester.start::<home::Page>(()).await;
    tester.click("sign_out").await;
    tester.assert_page::<sign_in::Page>();
    tester
        .start::<public::actor::Page>(public::actor::Opened::default())
        .await;
    tester.assert_page::<sign_in::Page>();
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn after_five_wrong_passwords_a_name_waits_even_with_the_right_one_and_others_do_not() {
    let (mut tester, _pool) = anonymous_shop("crudifier_shop_attempts").await;
    let limited = "Too many attempts.";
    for _ in 0..5 {
        sign_in_as(&mut tester, "ana", "wrong").await;
        tester
            .assert_contains("The name or the password is wrong.")
            .assert_not_contains(limited);
    }
    sign_in_as(&mut tester, "ana", "secret").await;
    tester.assert_page::<sign_in::Page>().assert_contains(limited);

    // A name of no user counts too, and answers the same.
    for _ in 0..5 {
        sign_in_as(&mut tester, "nobody", "wrong").await;
        tester.assert_contains("The name or the password is wrong.");
    }
    sign_in_as(&mut tester, "nobody", "wrong").await;
    tester.assert_contains(limited);

    sign_in_as(&mut tester, "rita", "also secret").await;
    tester.assert_page::<home::Page>();
}

/// The names tried from an address have a limit of their own, which is the proxy's when its headers do not agree on who
/// the client is.
#[tokio::test]
async fn the_names_tried_by_a_client_no_proxy_says_for_certain_are_limited_by_the_proxy_s_address() {
    let pool = connect("postgres://127.0.0.1:1/none").unwrap();
    let proxy: SocketAddr = "10.0.0.1:4000".parse().unwrap();
    let app = builder(&pool, rights(), &[], Mode::Development)
        .https(Https::host("localhost").behind_proxy([proxy.ip()]))
        .build();
    let mut tester = Tester::new(app).with_extension(PeerAddress(proxy));
    tester.set_header(HeaderName::from_static("x-forwarded-for"), "198.51.100.1");
    let limited = "Too many attempts.";
    for name in 0..50 {
        tester.set_header(FORWARDED, &format!("for=203.0.113.{name}"));
        sign_in_as(&mut tester, &format!("name-{name}"), "wrong").await;
        tester
            .assert_contains("The name or the password is wrong.")
            .assert_not_contains(limited);
    }
    sign_in_as(&mut tester, "one more", "wrong").await;
    tester.assert_page::<sign_in::Page>().assert_contains(limited);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_reader_only_reads_and_not_the_audit_log() {
    let (mut tester, pool) = anonymous_shop("crudifier_shop_reader").await;
    sign_in_as(&mut tester, "rita", "also secret").await;
    tester
        .start::<public::language::Page>(public::language::Opened::default())
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("English")
        .assert_contains("href=\"/public/film\"")
        .assert_not_contains("href=\"/audit\"")
        .assert_not_contains(&format!("data-dt-action=\"{EDIT_ACTION}\""))
        .assert_not_contains(&format!("data-dt-action=\"{DELETE_ACTION}\""));
    assert!(tester.element("crud:toolbar:new").is_none(), "no «New»");

    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", DELETE_ACTION), ("key", "1")])
        .await;
    assert_eq!(tester.status(), StatusCode::FORBIDDEN);
    assert_eq!(texts(&pool, "select trim(name) from language").await, ["English"]);

    tester.start::<audit::Page>(()).await;
    tester.assert_status(StatusCode::FORBIDDEN);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn every_change_is_in_the_audit_log_with_who_made_it() {
    let (mut tester, pool) = shop("crudifier_shop_audit").await;
    tester
        .start::<public::language::Page>(public::language::Opened::default())
        .await;
    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Spanish")
        .fill("fields:last_update", "2026-12-31T14:30")
        .submit_with("save")
        .await;
    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", DELETE_ACTION), ("key", "2")])
        .await;
    tester.form("crud:delete:confirm").submit_with("yes").await;
    assert_eq!(
        texts(
            &pool,
            "select concat_ws(' ', changed_by, changed_table, changed_key, action) from bails_audit order by id"
        )
        .await,
        ["ana language 2 insert", "ana language 2 delete"]
    );

    tester.start::<audit::Page>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(">created<")
        .assert_contains(">deleted<")
        .assert_contains(">ana<");
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_table_changed_since_the_project_was_written_has_no_pages_and_the_home_page_says_so() {
    let (_tester, pool) = anonymous_shop("crudifier_shop_drift").await;
    assert_eq!(shop_admin::drift(&pool).await.unwrap(), [], "the shop is as written, its audit log aside");

    sqlx::raw_sql("alter table language add column code text")
        .execute(&pool)
        .await
        .unwrap();
    let drift = shop_admin::drift(&pool).await.unwrap();
    let shown: Vec<String> = drift.iter().map(ToString::to_string).collect();
    assert_eq!(shown, ["public.language: column code is new"]);

    let mut tester = Tester::new(builder(&pool, rights(), &drift, Mode::Development).build());
    sign_in_as(&mut tester, "ana", "secret").await;
    tester
        .assert_page::<home::Page>()
        .assert_contains("Changed since the project was written, without pages:")
        .assert_contains("public.language");
    tester
        .start::<public::language::Page>(public::language::Opened::default())
        .await;
    tester.assert_status(StatusCode::FORBIDDEN);
    tester
        .start::<public::film::Page>(public::film::Opened::default())
        .await;
    tester.assert_status(StatusCode::OK);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn the_style_and_the_language_a_user_chooses_are_kept_for_the_next_session() {
    let (mut tester, pool) = shop("crudifier_shop_choices").await;
    tester
        .start::<public::film::Page>(public::film::Opened::default())
        .await;
    tester
        .assert_contains("antilia-theme-browser")
        .assert_contains(">2.99<");

    tester.click("choices:style-navy").await;
    tester.click("choices:language-de").await;
    tester
        .start::<public::film::Page>(public::film::Opened::default())
        .await;
    tester
        .assert_contains("<html lang=\"de\"")
        .assert_contains("antilia-theme-navy")
        .assert_contains(">2,99<")
        .assert_contains("Abmelden");

    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:language_id", "1")
        .submit_with("save")
        .await;
    tester.assert_contains("„Title“ ist ein Pflichtfeld.");

    let kept = ["admin-style", "admin-language"].map(|name| (name, tester.cookie(name).unwrap().to_owned()));
    let mut next = Tester::new(builder(&pool, rights(), &[], Mode::Development).build());
    for (name, value) in &kept {
        next.set_cookie(name, value);
    }
    next.start::<sign_in::Page>(()).await;
    next.assert_contains("<html lang=\"de\"")
        .assert_contains("antilia-theme-navy");

    for theme in bails_crudifier::THEMES {
        assert!(
            antilia_widgets::Theme::named(theme).is_some(),
            "{theme} is a style of Bails Widgets"
        );
    }

    // A cookie that names no style gives the application's.
    let mut other = Tester::new(builder(&pool, rights(), &[], Mode::Development).build());
    other.set_cookie("admin-style", "neon");
    other.start::<sign_in::Page>(()).await;
    other.assert_contains("antilia-theme-browser");
}

thread_local! {
    /// Whether the last event had its page say what it needs, rather than load everything.
    static SAID: Cell<Option<bool>> = const { Cell::new(None) };
}

/// The page `P`, which tells what its `load_for_event` answers.
struct Watched<P>(PhantomData<P>);

impl<P: DataPage> DataPage for Watched<P> {
    type Params = P::Params;
    type State = P::State;
    type Data = P::Data;

    async fn init(params: P::Params, cx: &PageContext<'_>) -> bails::Result<P::State> {
        P::init(params, cx).await
    }

    async fn load(state: &P::State, cx: &PageContext<'_>) -> bails::Result<P::Data> {
        P::load(state, cx).await
    }

    async fn load_for_event(
        state: &P::State,
        target: &ComponentPath,
        cx: &PageContext<'_>,
    ) -> bails::Result<Option<P::Data>> {
        let data = P::load_for_event(state, target, cx).await?;
        SAID.set(Some(data.is_some()));
        Ok(data)
    }

    fn build(page: &Loaded<P::State, P::Data>) -> Box<dyn Component<Loaded<P::State, P::Data>>> {
        P::build(page)
    }
}

/// Ana, on the page `P` of the shop of `pool` opened with `params`.
async fn watched<P: DataPage>(pool: &PgPool, params: P::Params) -> Tester {
    let app = builder(pool, rights(), &[], Mode::Development).mount::<Watched<P>>("/watched");
    let mut tester = Tester::new(app.build());
    sign_in_as(&mut tester, "ana", "secret").await;
    tester.start::<Watched<P>>(params).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// Sorts the table of the panel at `path` by `sort`, shows its next page and chooses an action of its row `key`, if
/// any: only that one needs the rows.
async fn assert_asked(tester: &mut Tester, path: &str, sort: &str, row: Option<(&str, &str)>) {
    let sort = format!("{SORT_ACTION_PREFIX}{sort}");
    let events = [(&*sort, "", true), (NEXT_PAGE_ACTION, "", true)];
    for (action, key, said) in events.into_iter().chain(row.map(|(action, key)| (action, key, false))) {
        tester
            .fire_with(&format!("{path}:table"), ACTION_EVENT, &[("action", action), ("key", key)])
            .await;
        tester.assert_status(StatusCode::OK);
        assert_eq!(SAID.take(), Some(said), "{action} of {path}");
    }
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn the_pages_say_what_their_events_need_of_the_rows() {
    let (mut tester, pool) = shop("crudifier_shop_event_loads").await;
    rentals(&mut tester, &pool).await;

    let mut tester = watched::<sales::rental::Page>(&pool, sales::rental::Opened::default()).await;
    assert_asked(&mut tester, "crud", "rented_at", Some((EDIT_ACTION, "1"))).await;
    tester.click("crud:edit:form:cancel").await;
    tester
        .form("crud:facets:form")
        .submit_with("groups:film_id:pick")
        .await;
    tester.assert_status(StatusCode::OK).assert_updated("picker0:pick");
    assert_asked(&mut tester, "picker0:pick:list", "title", Some((SELECT_ACTION, "1"))).await;

    let mut tester = watched::<sales::rental::by_film_id::Page>(&pool, sales::rental::by_film_id::Opened::of(&1)).await;
    assert_asked(&mut tester, "crud", "rented_at", Some((EDIT_ACTION, "1"))).await;

    let mut tester = watched::<public::film_list::Page>(&pool, ()).await;
    assert_asked(&mut tester, "crud", "title", None).await;

    let mut tester = watched::<audit::Page>(&pool, ()).await;
    assert_asked(&mut tester, "crud", "changed_at", None).await;
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_value_whose_type_has_no_field_is_shown_and_left_as_it_is() {
    let (mut tester, pool) = shop("crudifier_shop_shown").await;
    sqlx::raw_sql(
        "update film set special_features = '{Trailers,Commentaries}';
         insert into sales.badge (name, photo, valid) values ('Ana', '\\x010203', '[2026-01-01,2027-01-01)');",
    )
    .execute(&pool)
    .await
    .unwrap();
    tester.start::<public::film::Page>(public::film::Opened::default()).await;
    tester.assert_status(StatusCode::OK).assert_contains(">{Trailers,Commentaries}<");
    tester.start::<sales::badge::Page>(sales::badge::Opened::default()).await;
    // Its photograph is required, and no form writes it.
    tester
        .assert_status(StatusCode::OK).assert_contains(">3 B<").assert_contains(">[2026-01-01,2027-01-01)<")
        .assert_contains(EDIT_ACTION)
        .assert_invisible("crud:toolbar:new");

    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", EDIT_ACTION), ("key", "1")])
        .await;
    tester.assert_contains("<output");
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Ana Lopez")
        .submit_with("save")
        .await;
    assert_eq!(texts(&pool, "select concat_ws(' ', name, photo::text, valid) from sales.badge").await, ["Ana Lopez \\x010203 [2026-01-01,2027-01-01)"]);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_page_says_the_comments_of_its_table_and_its_columns() {
    let (mut tester, _pool) = shop("crudifier_shop_comments").await;
    tester.start::<public::film::Page>(public::film::Opened::default()).await;
    tester.assert_contains("<p class=\"admin-comment\">A film the shop rents</p>");
    tester.click("crud:toolbar:new").await;
    tester
        .assert_attribute("crud:edit:form:fields:rental_rate", "aria-describedby", "help-rental_rate")
        .assert_contains(">What a rental costs</small>");
}

#[test]
fn every_language_has_every_text() {
    shop_admin::texts().check().unwrap();
}

/// The link of the list shown that asks to `ask` the view `id`, if it has one.
fn view_link(tester: &Tester, ask: &str, id: &str) -> Option<String> {
    let html = tester.html();
    let mut links = html.split("href=\"").skip(1).filter_map(|rest| rest.split('"').next());
    let link = links.find(|link| link.contains(&format!("view-{ask}-{id}")))?;
    Some(link.replace("&amp;", "&"))
}

/// Opens the view `id` of the list shown, or deletes it, by its link.
async fn ask_view(tester: &mut Tester, ask: &str, id: &str) {
    let link = view_link(tester, ask, id).expect("the list has the view");
    tester.get(&link).await;
    tester.assert_status(StatusCode::OK);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_view_is_saved_for_its_user_or_shared_and_shows_its_reader_no_more_than_the_list_does() {
    let (mut ana, pool) = shop("crudifier_shop_views").await;
    sqlx::raw_sql(
        "insert into language (name) values ('Spanish');
         insert into film (title, language_id, rental_rate) values ('Coco', 2, 1);",
    )
    .execute(&pool)
    .await
    .unwrap();
    // A name that no other text of the page holds.
    sqlx::raw_sql("update language set name = 'Latin' where language_id = 1")
        .execute(&pool)
        .await
        .unwrap();
    let user = async |name: &str, roles: &str| {
        let rights = Rights::new(roles, &format!("{name}:{name}:secret")).unwrap();
        let mut tester = Tester::new(builder(&pool, rights, &[], Mode::Development).build());
        tester.start::<sign_in::Page>(()).await;
        let form = tester.form("sign_in").fill("name", name).fill("password", "secret");
        form.submit().await;
        tester.start::<public::film::Page>(public::film::Opened::default()).await;
        tester
    };
    ana.start::<public::film::Page>(public::film::Opened::default()).await;
    ana.assert_contains(">Alien<").assert_contains(">Coco<");
    ana.form("crud:facets:form")
        .select_many("groups:language_id:values", &["1"])
        .submit_with("apply")
        .await;
    ana.assert_contains("Latin");
    ana.assert_contains(">Alien<").assert_not_contains(">Coco<");
    ana.form("crud:saved:form").fill("name", "Mine").submit_with("save").await;
    ana.form("crud:saved:form")
        .fill("name", "Ours")
        .check("shared", true)
        .submit_with("save")
        .await;
    ana.assert_contains(">Mine</a>").assert_contains(">Ours</a>");
    let id = async |name: &str| {
        texts(&pool, &format!("select id from bails_view where view_name = '{name}'"))
            .await
            .remove(0)
    };
    let (mine, ours) = (id("Mine").await, id("Ours").await);

    // A reader of the films alone sees the view shared, and the key of its language, not its name.
    let mut dan = user("dan", "[roles.dan]\n\"public.film\" = [\"read\"]").await;
    dan.assert_status(StatusCode::OK)
        .assert_contains(">Ours</a>")
        .assert_not_contains(">Mine</a>");
    ask_view(&mut dan, "open", &ours).await;
    dan.assert_contains(">Alien<")
        .assert_not_contains(">Coco<")
        .assert_not_contains("Latin");
    // Another's view is not theirs to delete; their own is.
    assert_eq!(view_link(&dan, "delete", &ours), None);
    dan.form("crud:saved:form").fill("name", "Dan's").submit_with("save").await;
    let names = "select view_name from bails_view order by view_name";
    assert_eq!(texts(&pool, names).await, ["Dan's", "Mine", "Ours"]);
    ask_view(&mut dan, "delete", &id("Dan''s").await).await;
    assert_eq!(texts(&pool, names).await, ["Mine", "Ours"]);
    let open = view_link(&dan, "open", &ours).unwrap();
    for (ask, id) in [("open", &mine), ("delete", &ours)] {
        dan.get(&open.replace(&format!("view-open-{ours}"), &format!("view-{ask}-{id}")))
            .await;
        dan.assert_status(StatusCode::FORBIDDEN);
    }
    assert_eq!(texts(&pool, names).await, ["Mine", "Ours"]);

    // Who may not read the films gets no page, and so no view of them.
    let eve = user("eve", "[roles.eve]\n\"public.actor\" = [\"read\"]").await;
    eve.assert_status(StatusCode::FORBIDDEN).assert_not_contains("Ours");
}

/// The bars or points of the chart shown, as `label: value`, in their order.
fn drawn(tester: &Tester) -> Vec<String> {
    let html = tester.html();
    let titles = html.split("antilia-chart-svg").skip(1).flat_map(|chart| chart.split("<title>").skip(1));
    titles
        .filter_map(|rest| rest.split("</title>").next().map(str::to_owned))
        .collect()
}

/// Draws the chart of the list shown, grouped by `by` and measured by `measure`.
async fn chart(tester: &mut Tester, by: &str, measure: &str) {
    tester.click("crud:views:chart").await;
    let form = tester.form("crud:table:form").select("by", by).select("measure", measure);
    form.submit_with("show").await;
    tester.assert_status(StatusCode::OK);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_list_is_drawn_and_grouped_by_its_columns_with_the_sums_of_its_amounts() {
    let (mut tester, pool) = shop("crudifier_shop_charts").await;
    sqlx::raw_sql(
        "update language set name = 'Latin' where language_id = 1;
         insert into language (name) values ('Spanish');
         insert into film (title, language_id, rental_rate, rating) values ('Coco', 2, 1, 'PG'), ('Up', 1, 3, 'R');
         insert into sales.import_log values ('started', '2026-05-02'), ('stopped', '2026-05-03');",
    )
    .execute(&pool)
    .await
    .unwrap();
    tester.start::<public::film::Page>(public::film::Opened::default()).await;
    chart(&mut tester, "language_id", "sum:rental_rate").await;
    assert_eq!(drawn(&tester), ["Latin: 5.99", "Spanish: 1"]);
    chart(&mut tester, "rating", "count").await;
    assert_eq!(drawn(&tester), ["R: 2", "PG: 1"]);

    // A bar shows its rows, and is chosen among the facets, which keep it when they are sent.
    chart(&mut tester, "language_id", "average:rental_rate").await;
    let html = tester.html();
    let mut links = html.split("href=\"").skip(1).filter_map(|rest| rest.split('"').next());
    let english = links.find(|link| link.contains(".point-31~")).unwrap().replace("&amp;", "&");
    tester.get(&english).await;
    tester.assert_text("crud:chips:chip:0:text", "Latin");
    tester.assert_contains(">Alien<").assert_not_contains(">Coco<");
    tester.form("crud:facets:form").submit_with("apply").await;
    tester.assert_contains(">Alien<").assert_not_contains(">Coco<");

    tester.click("crud:views:groups").await;
    let form = tester.form("crud:groups:form").select("by", "language_id");
    form.submit_with("show").await;
    tester
        .assert_contains(">Latin<")
        .assert_contains("2 rows")
        .assert_contains("Sum of Rental rate: 5.99")
        .assert_not_contains("Spanish: ");

    // Those of one language, a detail of it.
    let of = public::film::by_language_id::Opened::of(&1);
    tester.start::<public::film::by_language_id::Page>(of).await;
    chart(&mut tester, "rating", "sum:rental_rate").await;
    assert_eq!(drawn(&tester).len(), 1, "{:?}", drawn(&tester));
    assert!(drawn(&tester)[0].ends_with(": 5.99"));

    // One without a key is only listed, and drawn too.
    tester.start::<sales::import_log::Page>(()).await;
    chart(&mut tester, "read_at:month", "count").await;
    assert_eq!(drawn(&tester), ["2026-05: 2"]);

    // Who may not read the languages sees their keys.
    let rights = Rights::new("[roles.dan]\n\"public.film\" = [\"read\"]", "dan:dan:secret").unwrap();
    let mut dan = Tester::new(builder(&pool, rights, &[], Mode::Development).build());
    dan.start::<sign_in::Page>(()).await;
    let form = dan.form("sign_in").fill("name", "dan").fill("password", "secret");
    form.submit().await;
    dan.start::<public::film::Page>(public::film::Opened::default()).await;
    chart(&mut dan, "language_id", "count").await;
    assert_eq!(drawn(&dan), ["1: 2", "2: 1"]);
    dan.assert_not_contains("Latin");
}

/// The application starts and works for a user of the database that may not create tables, once its own two are there
/// (#1793).
#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn a_user_of_the_database_without_the_right_to_create_tables_is_enough() {
    let (_, pool) = anonymous_shop("crudifier_shop_clerk").await;
    sqlx::raw_sql(
        "do $$ begin create role crudifier_shop_clerk login password 'clerk';
            exception when duplicate_object then null; end $$;
         grant usage on schema public, sales to crudifier_shop_clerk;
         grant select, insert, update, delete on all tables in schema public, sales to crudifier_shop_clerk;
         grant usage on all sequences in schema public, sales to crudifier_shop_clerk;
         revoke update, delete on bails_audit from crudifier_shop_clerk;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let options = (*pool.connect_options()).clone().username("crudifier_shop_clerk").password("clerk");
    let clerk = PgPool::connect_with(options).await.unwrap();

    audit::create(&clerk).await.expect("the log is there");
    views::create(&clerk).await.expect("the table of the views is there");
    shop_admin::drift(&clerk).await.unwrap();
    let mut tester = Tester::new(builder(&clerk, rights(), &[], Mode::Development).build());
    sign_in_as(&mut tester, "ana", "secret").await;
    tester.start::<public::language::Page>(public::language::Opened::default()).await;
    tester.assert_contains("English");
    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Latin")
        .fill("fields:last_update", "2026-12-31T14:30")
        .submit_with("save")
        .await;
    assert_eq!(texts(&pool, "select action from bails_audit").await, ["insert"]);

    pool.execute("drop table bails_view").await.unwrap();
    let error = views::create(&clerk).await.unwrap_err();
    assert!(error.to_string().contains("the table bails_view is not there"), "{error}");
}
