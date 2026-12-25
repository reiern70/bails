//! The admin application bails-crudifier wrote for a MySQL or MariaDB database (#1253), driven with the tester: every
//! page lists, searches, sorts and filters its rows; rows are added, edited and deleted at keys that are numbered,
//! given, of several columns, of an enum and of texts apart only by their case; what the database refuses is told; and
//! every change is in the audit log.

mod common;

use antilia_widgets::crud::{DELETE_ACTION, EDIT_ACTION, NEW_ACTION};
use antilia_widgets::table::ACTION_EVENT;
use bails::Mode;
use bails_test::{StatusCode, Tester};
use shop_admin::access::Rights;
use shop_admin::{audit, builder, home, shop, sign_in};
use sqlx::mysql::MySqlPool;
use sqlx::{AssertSqlSafe, Row};

/// The shop in a new database `name`, and a tester of the application on it, Ana signed in.
async fn shop(name: &str) -> (Tester, MySqlPool) {
    let pool = common::shop(name).await;
    let mut tester = Tester::new(builder(&pool, common::rights(), &[], Mode::Development).build());
    tester.start::<sign_in::Page>(()).await;
    tester
        .form("sign_in")
        .fill("name", "ana")
        .fill("password", "secret")
        .submit()
        .await;
    tester.assert_page::<home::Page>();
    (tester, pool)
}

/// The rows `sql` reads, each its first column as text.
async fn texts(pool: &MySqlPool, sql: &str) -> Vec<String> {
    sqlx::query(AssertSqlSafe(sql))
        .fetch_all(pool)
        .await
        .unwrap()
        .iter()
        .map(|row| row.get(0))
        .collect()
}

async fn act(tester: &mut Tester, action: &str, key: &str) {
    tester
        .fire_with("crud:table", ACTION_EVENT, &[("action", action), ("key", key)])
        .await;
    tester.assert_status(StatusCode::OK);
}

async fn delete(tester: &mut Tester, key: &str) {
    act(tester, DELETE_ACTION, key).await;
    tester.form("crud:delete:confirm").submit_with("yes").await;
    tester.assert_status(StatusCode::OK);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn every_page_lists_its_rows() {
    let (mut tester, pool) = shop("crudifier_shop_pages").await;
    sqlx::raw_sql(
        "insert into film_actor values (1, 1);
         insert into rental (film_id, due, day) values (1, '2026-12-31 14:30:00', '2026-12-31');
         insert into payment values (1, '2026-05-01', 3.50);
         insert into rating_fee values ('it''s', 1);
         insert into `Note` (`Text`, `order`, `rank`, `a``b`, data) values ('Call', 3, 4, 'x', '[1]');",
    )
    .execute(&pool)
    .await
    .unwrap();
    tester.start::<home::Page>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("href=\"/shop/film\"");
    tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(">Alien<")
        .assert_contains(">2.99<")
        .assert_contains(">18446744073709551615<")
        .assert_contains(">1979<");
    macro_rules! listed {
        ($($table:ident $text:literal),*) => {$(
            tester.start::<shop::$table::Page>(shop::$table::Opened::default()).await;
            tester.assert_status(StatusCode::OK).assert_contains($text);
        )*};
    }
    listed!(
        actor ">ana@example.org<",
        language ">English",
        film_actor "data-key=\"1,1\"",
        rental "data-key=\"1\"",
        payment "data-key=\"2026-05-01,1\"",
        rating_fee "data-key=\"it&#39;s\"",
        shelf ">Sci-fi<",
        note ">Call<",
        coupon "data-key=\"0a1b2c3d-0000-4000-8000-000000000001\""
    );
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn a_language_is_added_edited_and_deleted_and_the_log_says_so() {
    let (mut tester, pool) = shop("crudifier_shop_language").await;
    tester
        .start::<shop::language::Page>(shop::language::Opened::default())
        .await;
    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Español")
        .fill("fields:last_update", "2026-12-31T14:30")
        .submit_with("save")
        .await;
    let read =
        "select concat(name, ' ', date_format(last_update, '%Y-%m-%d %H:%i')) from language where language_id > 2";
    assert_eq!(texts(&pool, read).await, ["Español 2026-12-31 14:30"]);

    act(&mut tester, EDIT_ACTION, "3").await;
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Français")
        .submit_with("save")
        .await;
    assert_eq!(texts(&pool, read).await, ["Français 2026-12-31 14:30"]);
    // Saved as it was, it is no conflict with itself.
    act(&mut tester, EDIT_ACTION, "3").await;
    tester.form("crud:edit:form").submit_with("save").await;
    assert_eq!(texts(&pool, read).await, ["Français 2026-12-31 14:30"]);
    // A film refers to it (#1531).
    delete(&mut tester, "1").await;
    tester.assert_contains("The database refused to delete this record");
    assert_eq!(texts(&pool, "select 'there' from language where language_id = 1").await, ["there"]);
    delete(&mut tester, "3").await;
    assert!(texts(&pool, read).await.is_empty());

    let log = texts(
        &pool,
        "select concat_ws(' ', changed_by, changed_table, changed_key, action) from bails_audit order by id",
    )
    .await;
    assert_eq!(log.first().unwrap(), "ana language 3 insert");
    assert_eq!(log.last().unwrap(), "ana language 3 delete");
    tester.start::<audit::Page>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("Français")
        .assert_not_contains("+00<");
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn a_film_is_added_with_its_numbers_edited_and_refused() {
    let (mut tester, pool) = shop("crudifier_shop_film").await;
    tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:title", "Coco")
        .fill("fields:language_id", "1")
        .fill("fields:rental_rate", "3.50")
        .fill("fields:release_year", "2017")
        .fill("fields:copies", "18446744073709551614")
        .fill("fields:stars", "-3")
        .fill("fields:score", "0.25")
        .fill("fields:shown_at", "21:15:00")
        .select("fields:rating", "PG-13")
        .submit_with("save")
        .await;
    let read = "select concat_ws(' ', title, rental_rate, release_year, copies, stars, score, shown_at, rating, \
                title_length) from film where film_id = 3";
    assert_eq!(
        texts(&pool, read).await,
        ["Coco 3.50 2017 18446744073709551614 -3 0.25 21:15:00 PG-13 4"]
    );
    act(&mut tester, EDIT_ACTION, "3").await;
    tester
        .form("crud:edit:form")
        .fill("fields:title", "Coco 2")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, read).await,
        ["Coco 2 3.50 2017 18446744073709551614 -3 0.25 21:15:00 PG-13 6"]
    );
    // What the database checks, a film without a rate and what a trigger raises; and a rate below its check, of too many
    // digits, and a number too large, which the form refuses.
    for (title, field, value, told) in [
        ("Free", "fields:rental_rate", "0", "The database does not accept this value"),
        ("Rate", "fields:rental_rate", "-1", "must be at least 0"),
        ("Digits", "fields:rental_rate", "1.234", "takes at most 2 digits before"),
        ("Stars", "fields:stars", "1000", "aria-invalid"),
        ("refused", "fields:stars", "1", "The database refused this record"),
    ] {
        tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
        tester.click("crud:toolbar:new").await;
        tester
            .form("crud:edit:form")
            .fill("fields:title", title)
            .fill("fields:language_id", "1")
            .fill("fields:rental_rate", "1")
            .fill(field, value)
            .submit_with("save")
            .await;
        tester
            .assert_status(StatusCode::OK)
            .assert_contains(told)
            .assert_not_contains("the shop refuses this title");
        if field == "fields:rental_rate" {
            tester.assert_attribute("crud:edit:form:fields:rental_rate", "aria-invalid", "true");
        }
        let there = format!("select title from film where title = '{title}'");
        assert!(texts(&pool, &there).await.is_empty(), "{title}");
    }
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn rows_are_edited_and_deleted_by_the_keys_the_user_gives() {
    let (mut tester, pool) = shop("crudifier_shop_keys").await;
    tester
        .start::<shop::film_actor::Page>(shop::film_actor::Opened::default())
        .await;
    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:actor_id", "1")
        .fill("fields:film_id", "2")
        .submit_with("save")
        .await;
    tester.assert_contains("data-key=\"1,2\"");
    delete(&mut tester, "1,2").await;
    assert!(
        texts(&pool, "select concat(film_id, '') from film_actor")
            .await
            .is_empty()
    );

    // Two keys of a binary collation, apart only by their case.
    tester.start::<shop::shelf::Page>(shop::shelf::Opened::default()).await;
    act(&mut tester, EDIT_ACTION, "a-1").await;
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Tragedy")
        .submit_with("save")
        .await;
    let read = "select cast(concat(code, ' ', name) as char) from shelf order by code";
    assert_eq!(texts(&pool, read).await, ["A-1 Sci-fi", "a-1 Tragedy"]);
    delete(&mut tester, "A-1").await;
    assert_eq!(texts(&pool, read).await, ["a-1 Tragedy"]);

    sqlx::raw_sql("insert into rating_fee values ('it''s', 1.50), ('PG', 2.00)")
        .execute(&pool)
        .await
        .unwrap();
    tester
        .start::<shop::rating_fee::Page>(shop::rating_fee::Opened::default())
        .await;
    act(&mut tester, EDIT_ACTION, "it's").await;
    tester
        .form("crud:edit:form")
        .fill("fields:fee", "1.75")
        .submit_with("save")
        .await;
    delete(&mut tester, "PG").await;
    assert_eq!(
        texts(&pool, "select concat(rating, ' ', fee) from rating_fee").await,
        ["it's 1.75"]
    );
}

/// Values out of a day and out of an enum are listed, and an edit of other fields leaves them (#1532).
#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn a_time_beyond_a_day_and_an_empty_enum_are_listed_and_kept() {
    let (mut tester, pool) = shop("crudifier_shop_odd").await;
    // Out of strict mode, on a connection of its own.
    let mut lax = pool.acquire().await.unwrap().detach();
    sqlx::raw_sql(
        "set session sql_mode = '';
         insert into film (title, language_id, rental_rate, rating, shown_at) values
            ('Long', 1, 1, 'X', '100:00:00'), ('Before', 1, 1, 'G', '-838:59:59');
         insert into rating_fee values ('X', 1.50);",
    )
    .execute(&mut lax)
    .await
    .unwrap();
    let read = "select concat_ws('|', title, rating, shown_at) from film where film_id > 2 order by film_id";
    assert_eq!(texts(&pool, read).await, ["Long||100:00:00", "Before|G|-838:59:59"]);
    tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(">100:00:00<")
        .assert_contains(">-838:59:59<")
        .assert_contains(">&#39;&#39;<");
    for (key, title) in [("3", "Longer"), ("4", "Earlier")] {
        act(&mut tester, EDIT_ACTION, key).await;
        tester
            .form("crud:edit:form")
            .fill("fields:title", title)
            .submit_with("save")
            .await;
    }
    assert_eq!(texts(&pool, read).await, ["Longer||100:00:00", "Earlier|G|-838:59:59"]);
    act(&mut tester, EDIT_ACTION, "3").await;
    tester
        .form("crud:edit:form")
        .select("fields:rating", "PG")
        .fill("fields:shown_at", "-30:15")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, read).await,
        ["Longer|PG|-30:15:00", "Earlier|G|-838:59:59"]
    );

    // The empty value as a key.
    tester
        .start::<shop::rating_fee::Page>(shop::rating_fee::Opened::default())
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("data-key=\"&#39;&#39;\"");
    act(&mut tester, EDIT_ACTION, "''").await;
    tester
        .form("crud:edit:form")
        .fill("fields:fee", "1.75")
        .submit_with("save")
        .await;
    let read = "select concat(rating, '|', fee) from rating_fee";
    assert_eq!(texts(&pool, read).await, ["|1.75"]);
    delete(&mut tester, "''").await;
    assert!(texts(&pool, read).await.is_empty());
}

/// An edit of other fields leaves the zero dates, also one that may not be null (#1544).
#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn zero_dates_are_kept_by_an_edit_and_replaced_by_a_date() {
    let (mut tester, pool) = shop("crudifier_shop_zero").await;
    // Out of strict mode, on a connection of its own.
    let mut lax = pool.acquire().await.unwrap().detach();
    sqlx::raw_sql(
        "set session sql_mode = '';
         delete from rental;
         insert into rental (rental_id, film_id, rented_at, returned_at, due, day) values
            (7, 1, 0, 0, 0, 0), (8, 1, '2026-12-01 10:00:00', null, null, null);",
    )
    .execute(&mut lax)
    .await
    .unwrap();
    let read = "select concat_ws('|', rental_id, left(cast(rented_at as char), 10), \
                ifnull(left(cast(returned_at as char), 10), '-'), ifnull(left(cast(due as char), 10), '-'), \
                ifnull(day, '-')) from rental order by rental_id";
    let zero = "0000-00-00";
    let null = "8|2026-12-01|-|-|-";
    assert_eq!(
        texts(&pool, read).await,
        [&format!("7|{zero}|{zero}|{zero}|{zero}"), null]
    );
    tester
        .start::<shop::rental::Page>(shop::rental::Opened::default())
        .await;
    tester.assert_status(StatusCode::OK);

    // One date is given, the others are left.
    act(&mut tester, EDIT_ACTION, "7").await;
    tester
        .form("crud:edit:form")
        .fill("fields:day", "2026-12-24")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, read).await,
        [&format!("7|{zero}|{zero}|{zero}|2026-12-24"), null]
    );
    // A date that was given is taken away as any other.
    act(&mut tester, EDIT_ACTION, "7").await;
    tester
        .form("crud:edit:form")
        .fill("fields:day", "")
        .fill("fields:rented_at", "2026-12-02T10:00")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, read).await,
        [&format!("7|2026-12-02|{zero}|{zero}|-"), null]
    );
    // Now it is no zero date, so it is required again; a null stays one.
    for key in ["7", "8"] {
        act(&mut tester, EDIT_ACTION, key).await;
        tester
            .form("crud:edit:form")
            .fill("fields:rented_at", "")
            .fill("fields:day", "2026-12-25")
            .submit_with("save")
            .await;
        tester.assert_contains("aria-invalid=\"true\"");
        assert_eq!(
            texts(&pool, read).await,
            [&format!("7|2026-12-02|{zero}|{zero}|-"), null]
        );
        tester
            .start::<shop::rental::Page>(shop::rental::Opened::default())
            .await;
    }
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn a_note_whose_names_need_quotes_is_added_and_edited() {
    let (mut tester, pool) = shop("crudifier_shop_note").await;
    tester.start::<shop::note::Page>(shop::note::Opened::default()).await;
    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:text", "Call \"back\"?")
        .fill("fields:order", "3")
        .fill("fields:rank", "4")
        .fill("fields:a_b", "x")
        .fill("fields:data", r#"{"calls": [1, 2]}"#)
        .fill("fields:shelf_code", "a-1")
        .submit_with("save")
        .await;
    let read = "select cast(concat_ws(' ', `Text`, `order`, `rank`, `a``b`, json_extract(data, '$.calls[1]'), shelf_code) as char) \
                from `Note`";
    assert_eq!(texts(&pool, read).await, ["Call \"back\"? 3 4 x 2 a-1"]);
    act(&mut tester, EDIT_ACTION, "1").await;
    tester
        .form("crud:edit:form")
        .fill("fields:text", "Called")
        .submit_with("save")
        .await;
    assert_eq!(texts(&pool, read).await, ["Called 3 4 x 2 a-1"]);
    tester.start::<shop::note::Page>(shop::note::Opened::default()).await;
    tester.assert_contains(">Called<").assert_contains(">Drama<");
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn lists_are_searched_and_a_view_only_listed() {
    let (mut tester, pool) = shop("crudifier_shop_lists").await;
    sqlx::raw_sql("insert into import_log (line) values ('started'), ('stopped'), ('started')")
        .execute(&pool)
        .await
        .unwrap();
    tester.start::<shop::film_list::Page>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(">Alien<")
        .assert_not_contains(NEW_ACTION)
        .assert_not_contains(EDIT_ACTION);
    tester.start::<shop::import_log::Page>(()).await;
    tester
        .form("crud:toolbar:search")
        .fill("text", "sto")
        .submit_with("find")
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(">stopped<")
        .assert_not_contains(">started<");
    tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
    tester
        .form("crud:toolbar:search")
        .fill("text", "0% w")
        .submit_with("find")
        .await;
    tester.assert_contains(">100% Wolf<").assert_not_contains(">Alien<");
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
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn every_list_exports_the_rows_its_search_keeps() {
    let (mut tester, pool) = shop("crudifier_shop_export").await;
    sqlx::raw_sql(
        "insert into import_log (line) values ('started'), ('stopped');
         insert into rental (film_id, due, day) values (1, '2026-12-24 10:30:00', '2026-12-25');",
    )
    .execute(&pool)
    .await
    .unwrap();
    tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
    let csv = exported(&mut tester, "film").await;
    assert_eq!(csv.lines().count(), 3, "{csv}");
    for value in ["English", "2.99", "18446744073709551615", "0.1", "1979", "20:30:00", "true"] {
        assert!(csv.contains(&format!("\"{value}\"")), "{value}: {csv}");
    }
    tester
        .form("crud:toolbar:search")
        .fill("text", "0% w")
        .submit_with("find")
        .await;
    let csv = exported(&mut tester, "film").await;
    assert!(csv.contains("\"100% Wolf\"") && !csv.contains("\"Alien\""), "{csv}");

    tester
        .start::<shop::rental::Page>(shop::rental::Opened::default())
        .await;
    let csv = exported(&mut tester, "rental").await;
    assert!(csv.contains("\"2026-12-24T10:30:00\",\"2026-12-25\""), "{csv}");
    tester.start::<shop::film_list::Page>(()).await;
    assert!(exported(&mut tester, "film_list").await.contains("\"Alien\""));
    tester.start::<shop::import_log::Page>(()).await;
    assert!(exported(&mut tester, "import_log").await.contains("\"stopped\""));
    tester
        .start::<shop::film::by_language_id::Page>(shop::film::by_language_id::Opened::of(&1))
        .await;
    let csv = exported(&mut tester, "film").await;
    assert!(csv.contains("\"Alien\"") && !csv.contains("\"100% Wolf\""), "{csv}");
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn a_table_that_changed_has_no_page() {
    let pool = common::shop("crudifier_shop_drift").await;
    assert_eq!(shop_admin::drift(&pool).await.unwrap(), []);
    sqlx::raw_sql("alter table actor drop column email")
        .execute(&pool)
        .await
        .unwrap();
    let drift = shop_admin::drift(&pool).await.unwrap();
    let changes: Vec<String> = drift.iter().map(ToString::to_string).collect();
    assert_eq!(changes, ["shop.actor: column email is gone"]);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn a_value_whose_type_has_no_field_is_shown_and_left_as_it_is() {
    let (mut tester, pool) = shop("crudifier_shop_shown").await;
    sqlx::raw_sql(
        "update film set special_features = 'Trailers,Commentaries', poster = repeat('x', 1536) where film_id = 1;
         insert into badge (name, photo, flags, place) values ('Ana', x'010203', b'101', point(1, 2));",
    )
    .execute(&pool)
    .await
    .unwrap();
    tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
    tester.assert_status(StatusCode::OK).assert_contains(">Trailers,Commentaries<").assert_contains(">1.5 KB<");
    tester.start::<shop::badge::Page>(shop::badge::Opened::default()).await;
    // Its photograph is required, and no form writes it.
    tester
        .assert_status(StatusCode::OK).assert_contains(">3 B<").assert_contains(">101<").assert_contains(">POINT(1 2)<")
        .assert_contains(EDIT_ACTION)
        .assert_invisible("crud:toolbar:new");

    act(&mut tester, EDIT_ACTION, "1").await;
    tester.assert_contains("<output");
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Ana Lopez")
        .submit_with("save")
        .await;
    assert_eq!(texts(&pool, "select concat_ws(' ', name, hex(photo), bin(flags), st_astext(place)) from badge").await, ["Ana Lopez 010203 101 POINT(1 2)"]);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn a_page_says_the_comments_of_its_table_and_its_columns() {
    let (mut tester, _pool) = shop("crudifier_shop_comments").await;
    tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
    tester.assert_contains("<p class=\"admin-comment\">A film the shop rents</p>");
    tester.click("crud:toolbar:new").await;
    tester
        .assert_attribute("crud:edit:form:fields:title", "aria-describedby", "help-title")
        .assert_contains(">As the poster has it</small>");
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
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn a_view_is_saved_for_its_user_or_shared_and_shows_its_reader_no_more_than_the_list_does() {
    let (mut ana, pool) = shop("crudifier_shop_views").await;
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
        tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
        tester
    };
    ana.start::<shop::film::Page>(shop::film::Opened::default()).await;
    ana.assert_contains(">Alien<").assert_contains(">100% Wolf<");
    ana.form("crud:facets:form")
        .select_many("groups:language_id:values", &["1"])
        .submit_with("apply")
        .await;
    ana.assert_contains("Latin");
    ana.assert_contains(">Alien<").assert_not_contains(">100% Wolf<");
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
    let mut dan = user("dan", "[roles.dan]\n\"shop.film\" = [\"read\"]").await;
    dan.assert_status(StatusCode::OK)
        .assert_contains(">Ours</a>")
        .assert_not_contains(">Mine</a>");
    ask_view(&mut dan, "open", &ours).await;
    dan.assert_contains(">Alien<")
        .assert_not_contains(">100% Wolf<")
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
    let eve = user("eve", "[roles.eve]\n\"shop.actor\" = [\"read\"]").await;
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
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn a_list_is_drawn_and_grouped_by_its_columns_with_the_sums_of_its_amounts() {
    let (mut tester, pool) = shop("crudifier_shop_charts").await;
    sqlx::raw_sql(
        "update language set name = 'Latin' where language_id = 1;
         insert into film (title, language_id, rental_rate) values ('Up', 1, 3);",
    )
    .execute(&pool)
    .await
    .unwrap();
    tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
    chart(&mut tester, "language_id", "sum:rental_rate").await;
    assert_eq!(drawn(&tester), ["Latin: 5.99", "Spanish: 1"]);
    chart(&mut tester, "in_stock", "count").await;
    assert_eq!(drawn(&tester), ["Yes: 2", "No: 1"]);

    // A bar shows its rows, and is chosen among the facets, which keep it when they are sent.
    chart(&mut tester, "language_id", "average:rental_rate").await;
    let html = tester.html();
    let mut links = html.split("href=\"").skip(1).filter_map(|rest| rest.split('"').next());
    let english = links.find(|link| link.contains(".point-31~")).unwrap().replace("&amp;", "&");
    tester.get(&english).await;
    tester.assert_text("crud:chips:chip:0:text", "Latin");
    tester.assert_contains(">Alien<").assert_not_contains(">100% Wolf<");
    tester.form("crud:facets:form").submit_with("apply").await;
    tester.assert_contains(">Alien<").assert_not_contains(">100% Wolf<");

    tester.click("crud:views:groups").await;
    let form = tester.form("crud:groups:form").select("by", "language_id");
    form.submit_with("show").await;
    tester
        .assert_contains(">Latin<")
        .assert_contains("2 rows")
        .assert_contains("Sum of Rental rate: 5.99")
        .assert_not_contains("Spanish: ");

    // Those of one language, a detail of it.
    let of = shop::film::by_language_id::Opened::of(&1);
    tester.start::<shop::film::by_language_id::Page>(of).await;
    chart(&mut tester, "in_stock", "sum:rental_rate").await;
    assert_eq!(drawn(&tester).len(), 1, "{:?}", drawn(&tester));
    assert!(drawn(&tester)[0].ends_with(": 5.99"));

    // Who may not read the languages sees their keys.
    let rights = Rights::new("[roles.dan]\n\"shop.film\" = [\"read\"]", "dan:dan:secret").unwrap();
    let mut dan = Tester::new(builder(&pool, rights, &[], Mode::Development).build());
    dan.start::<sign_in::Page>(()).await;
    let form = dan.form("sign_in").fill("name", "dan").fill("password", "secret");
    form.submit().await;
    dan.start::<shop::film::Page>(shop::film::Opened::default()).await;
    chart(&mut dan, "language_id", "count").await;
    assert_eq!(drawn(&dan), ["1: 2", "2: 1"]);
    dan.assert_not_contains("Latin");
}
