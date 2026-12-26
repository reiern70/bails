//! The admin application bails-crudifier wrote for a SQLite database (#1252), driven with the tester: every page lists,
//! searches, sorts and filters its rows; rows are added, edited and deleted at keys that are numbered, given and of
//! several columns; what the database refuses is told; values of another type than their column's are left by an edit;
//! and every change is in the audit log.

mod common;

use antilia_widgets::crud::{DELETE_ACTION, EDIT_ACTION, NEW_ACTION};
use antilia_widgets::table::ACTION_EVENT;
use bails::Mode;
use bails_test::{StatusCode, Tester};
use shop_admin::access::Rights;
use shop_admin::{audit, builder, home, shop, sign_in};
use sqlx::sqlite::SqlitePool;
use sqlx::{AssertSqlSafe, Row};

/// The shop in a new file of the name `name`, and a tester of the application on it, Ana signed in.
async fn shop(name: &str) -> (Tester, SqlitePool) {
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
async fn texts(pool: &SqlitePool, sql: &str) -> Vec<String> {
    let rows = sqlx::query(AssertSqlSafe(sql)).fetch_all(pool).await.unwrap();
    rows.iter().map(|row| row.get(0)).collect()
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
async fn every_page_lists_its_rows() {
    let (mut tester, pool) = shop("pages").await;
    sqlx::raw_sql(
        "insert into film_actor values (1, 1);
         insert into rental (film_id, returned_at, day) values (1, '2026-12-31 14:30:00+00:00', '2026-12-31');
         insert into film_text values ('Alien', 'In space');
         insert into import_log values ('started', 7), ('stopped', 'x');
         insert into \"Note\" (\"Text\", \"order\", \"a\"\"b\", data) values ('Call', 3, 'x', '[1]');",
    )
    .execute(&pool)
    .await
    .unwrap();
    tester.start::<home::Page>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("href=\"/shop/film\"");
    macro_rules! listed {
        ($($table:ident($opened:expr) $($text:literal)+),*) => {$(
            tester.start::<shop::$table::Page>($opened).await;
            tester.assert_status(StatusCode::OK)$(.assert_contains($text))+;
        )*};
    }
    listed!(
        film(shop::film::Opened::default()) ">Alien<" ">2.99<" ">1979<" ">English<" ">1<",
        actor(shop::actor::Opened::default()) ">ana@example.org<",
        language(shop::language::Opened::default()) ">English<",
        film_actor(shop::film_actor::Opened::default()) "data-key=\"1,1\"",
        rental(shop::rental::Opened::default()) "data-key=\"1\"",
        shelf(shop::shelf::Opened::default()) ">Sci-fi<",
        note(shop::note::Opened::default()) ">Call<",
        coupon(shop::coupon::Opened::default()) "data-key=\"0a1b2c3d-0000-4000-8000-000000000001\"",
        film_text(()) ">In space<",
        film_list(()) ">Alien<" ">Alien!<" ">5.98<",
        import_log(()) ">started<" ">7<" ">x<"
    );
    tester.assert_not_contains(NEW_ACTION).assert_not_contains(EDIT_ACTION);
}

#[tokio::test]
async fn a_language_is_added_edited_and_deleted_and_the_log_says_so() {
    let (mut tester, pool) = shop("language").await;
    tester
        .start::<shop::language::Page>(shop::language::Opened::default())
        .await;
    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Español")
        .fill("fields:last_update", "2026-12-31 14:30:00")
        .submit_with("save")
        .await;
    let read = "select name || ' ' || last_update from language where language_id > 2";
    assert_eq!(texts(&pool, read).await, ["Español 2026-12-31 14:30:00"]);

    act(&mut tester, EDIT_ACTION, "3").await;
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Français")
        .submit_with("save")
        .await;
    assert_eq!(texts(&pool, read).await, ["Français 2026-12-31 14:30:00"]);
    // A film refers to it.
    delete(&mut tester, "1").await;
    tester.assert_contains("The database refused to delete this record");
    delete(&mut tester, "3").await;
    assert!(texts(&pool, read).await.is_empty());

    let log = texts(
        &pool,
        "select changed_by || ' ' || changed_table || ' ' || changed_key || ' ' || action from bails_audit order by id",
    )
    .await;
    assert_eq!(
        log,
        [
            "ana language 3 insert",
            "ana language 3 update",
            "ana language 3 delete"
        ]
    );
    tester.start::<audit::Page>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("Français")
        .assert_not_contains("+00<");
}

#[tokio::test]
async fn a_secret_is_written_and_nothing_shows_it() {
    let (mut tester, pool) = shop("secrets").await;
    sqlx::raw_sql(
        "insert into member (password_hash, name, api_key, password_changed_at)
            values ('hash-of-ana', 'Ana', 'key-of-ana', '2026-12-31 14:30:00');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let held = "select concat_ws(' ', name, password_hash, api_key) from member order by member_id";
    let secrets = ["hash-of", "key-of", "third-hash"];
    let shows_none = |tester: &Tester| {
        for secret in secrets {
            tester.assert_not_contains(secret);
        }
    };

    tester
        .start::<shop::member::Page>(shop::member::Opened::default())
        .await;
    tester.assert_contains(">Ana<").assert_contains("2026");
    shows_none(&tester);

    // An edit that leaves them empty keeps them.
    act(&mut tester, EDIT_ACTION, "1").await;
    tester.assert_contains("Not shown. Leave it empty to keep what it holds.");
    shows_none(&tester);
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Anna")
        .submit_with("save")
        .await;
    assert_eq!(texts(&pool, held).await, ["Anna hash-of-ana key-of-ana"]);
    shows_none(&tester);
    act(&mut tester, EDIT_ACTION, "1").await;
    tester
        .form("crud:edit:form")
        .fill("fields:api_key", "new-key-of-anna")
        .submit_with("save")
        .await;
    assert_eq!(texts(&pool, held).await, ["Anna hash-of-ana new-key-of-anna"]);
    shows_none(&tester);

    // A new row needs the one its column does.
    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Rita")
        .submit_with("save")
        .await;
    tester.assert_contains("Password hash is required");
    assert_eq!(texts(&pool, held).await.len(), 1);
    tester
        .form("crud:edit:form")
        .fill("fields:password_hash", "third-hash")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, held).await,
        ["Anna hash-of-ana new-key-of-anna", "Rita third-hash"]
    );
    shows_none(&tester);

    // The log says that they changed, and an export has none of them.
    let log = "select coalesce(\"before\", '') || ' ' || \"after\" from bails_audit order by id";
    let anna = r#""name":"Anna","password_changed_at":"2026-12-31 14:30:00""#;
    let ana = anna.replace("Anna", "Ana");
    assert_eq!(
        texts(&pool, log).await,
        [
            format!("{{{ana}}} {{{anna}}}"),
            format!(
                "{{{anna}}} {{{}}}",
                anna.replacen(',', r#","api_key":"(changed, not kept)","#, 1)
            ),
            r#" {"password_hash":"(changed, not kept)","name":"Rita","password_changed_at":null}"#.to_owned(),
        ]
    );
    tester.start::<audit::Page>(()).await;
    tester.assert_contains("(changed, not kept)");
    shows_none(&tester);
    tester
        .start::<shop::member::Page>(shop::member::Opened::default())
        .await;
    let csv = exported(&mut tester, "member").await;
    assert!(csv.contains("Rita"), "{csv}");
    assert!(!secrets.iter().any(|secret| csv.contains(secret)), "{csv}");
}

#[tokio::test]
async fn a_film_is_added_edited_and_refused() {
    let (mut tester, pool) = shop("film").await;
    tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:title", "Coco")
        .fill("fields:language_id", "1")
        .fill("fields:rental_rate", "3.5")
        .fill("fields:release_year", "2017")
        .fill("fields:score", "0.25")
        .fill("fields:shown_at", "21:15:00")
        .submit_with("save")
        .await;
    let read = "select concat_ws(' ', Title, rental_rate, release_year, score, shown_at, in_stock, title_length, \
                typeof(rental_rate), typeof(dubbed)) from Film where FilmId = 3";
    assert_eq!(texts(&pool, read).await, ["Coco 3.5 2017 0.25 21:15:00 0 4 real null"]);
    act(&mut tester, EDIT_ACTION, "3").await;
    tester
        .form("crud:edit:form")
        .fill("fields:title", "Coco 2")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, read).await,
        ["Coco 2 3.5 2017 0.25 21:15:00 0 6 real null"]
    );
    // What the database checks, a rate and what a trigger raises, and what the form refuses.
    for (title, field, value, told) in [
        ("Rate", "fields:rental_rate", "-1", "The database does not accept this value"),
        ("Year", "fields:release_year", "late", "aria-invalid"),
        ("Length", "fields:length", "0", "must be at least 1"),
        (
            "refused",
            "fields:release_year",
            "1",
            "The database refused this record",
        ),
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
        if title == "Rate" {
            tester.assert_attribute("crud:edit:form:fields:rental_rate", "aria-invalid", "true");
        }
        let there = format!("select Title from Film where Title = '{title}'");
        assert!(texts(&pool, &there).await.is_empty(), "{title}");
    }
}

#[tokio::test]
async fn rows_are_edited_and_deleted_by_the_keys_the_user_gives() {
    let (mut tester, pool) = shop("keys").await;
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
    assert!(texts(&pool, "select 'there' from film_actor").await.is_empty());

    tester.start::<shop::shelf::Page>(shop::shelf::Opened::default()).await;
    act(&mut tester, EDIT_ACTION, "a-1").await;
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Tragedy")
        .submit_with("save")
        .await;
    let read = "select code || ' ' || name from shelf order by code";
    assert_eq!(texts(&pool, read).await, ["A-1 Sci-fi", "a-1 Tragedy"]);
    delete(&mut tester, "A-1").await;
    assert_eq!(texts(&pool, read).await, ["a-1 Tragedy"]);
}

#[tokio::test]
async fn a_note_whose_names_need_quotes_is_added_and_edited() {
    let (mut tester, pool) = shop("note").await;
    tester.start::<shop::note::Page>(shop::note::Opened::default()).await;
    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:text", "Call \"back\"?")
        .fill("fields:order", "3")
        .fill("fields:a_b", "x")
        .fill("fields:data", r#"{"calls": [1, 2]}"#)
        .fill("fields:shelf_code", "a-1")
        .submit_with("save")
        .await;
    let read = "select concat_ws(' ', \"Text\", \"order\", \"a\"\"b\", json_extract(data, '$.calls[1]'), shelf_code) \
                from \"Note\"";
    assert_eq!(texts(&pool, read).await, ["Call \"back\"? 3 x 2 a-1"]);
    act(&mut tester, EDIT_ACTION, "1").await;
    tester
        .form("crud:edit:form")
        .fill("fields:text", "Called")
        .submit_with("save")
        .await;
    assert_eq!(texts(&pool, read).await, ["Called 3 x 2 a-1"]);
    tester.start::<shop::note::Page>(shop::note::Opened::default()).await;
    tester.assert_contains(">Called<").assert_contains(">Drama<");
}

/// SQLite holds a value of any type in a column, and a date in any form.
#[tokio::test]
async fn an_edit_leaves_the_values_of_another_type_or_form_it_does_not_change() {
    let (mut tester, pool) = shop("odd").await;
    sqlx::raw_sql(
        "insert into Film (Title, language_id, release_year, rental_rate, in_stock, score, shown_at, description)
            values ('Odd', 1, 'soon', 'free', 7, 'good', '9 pm', x'ff00');
         insert into rental (film_id, rented_at, returned_at, day)
            values (1, '2026-12-01T10:00:00.000Z', '2026-12-02T10:00:00+02:00', 1767177000);
         insert into \"Note\" (\"Text\", \"order\", data) values ('x', 'first', '[1,   2]');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let film = "select concat_ws('|', Title, release_year, rental_rate, in_stock, score, shown_at, hex(description)) \
                from Film where FilmId = 3";
    assert_eq!(texts(&pool, film).await, ["Odd|soon|free|7|good|9 pm|FF00"]);
    tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
    tester.assert_status(StatusCode::OK).assert_contains(">Odd<");
    for shown in ["soon", "free", "7", "good", "9 pm", "x'FF00'"] {
        tester.assert_contains(&format!(">{}<", shown.replace('\'', "&#39;")));
    }
    act(&mut tester, EDIT_ACTION, "3").await;
    tester
        .form("crud:edit:form")
        .fill("fields:title", "Odder")
        .fill("fields:rental_rate", "2")
        .submit_with("save")
        .await;
    assert_eq!(texts(&pool, film).await, ["Odder|soon|2|7|good|9 pm|FF00"]);

    let rental = "select concat_ws('|', film_id, rented_at, returned_at, day) from rental";
    tester
        .start::<shop::rental::Page>(shop::rental::Opened::default())
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("Dec 1, 2026")
        .assert_contains(">1767177000<");
    act(&mut tester, EDIT_ACTION, "1").await;
    tester
        .form("crud:edit:form")
        .fill("fields:film_id", "2")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, rental).await,
        ["2|2026-12-01T10:00:00.000Z|2026-12-02T10:00:00+02:00|1767177000"]
    );
    act(&mut tester, EDIT_ACTION, "1").await;
    tester
        .form("crud:edit:form")
        .fill("fields:day", "2026-12-24")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, rental).await,
        ["2|2026-12-01T10:00:00.000Z|2026-12-02T10:00:00+02:00|2026-12-24"]
    );

    tester.start::<shop::note::Page>(shop::note::Opened::default()).await;
    act(&mut tester, EDIT_ACTION, "1").await;
    tester
        .form("crud:edit:form")
        .fill("fields:text", "y")
        .submit_with("save")
        .await;
    let note = "select concat_ws('|', \"Text\", \"order\", data) from \"Note\"";
    assert_eq!(texts(&pool, note).await, ["y|first|[1,   2]"]);
}

/// The columns `ends`, `paid` and `day` hold seconds, milliseconds and Julian days, as the generator saw.
#[tokio::test]
async fn dates_held_as_numbers_are_shown_filtered_and_written_as_such() {
    let (mut tester, pool) = shop("counted").await;
    sqlx::raw_sql(
        "insert into shift values ('2026-12-30 08:00:00', 'Early', 1798646400, 1798713005750, 2461404.5),
            ('2026-12-31 08:00:00', 'Late', '2026-12-31 16:00:00', 'soon', 2461405.75);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let read = "select concat_ws('|', name, ends, paid, day, typeof(ends)) from shift order by starts";
    tester.start::<shop::shift::Page>(shop::shift::Opened::default()).await;
    tester.assert_status(StatusCode::OK).assert_contains(">soon<");
    for shown in ["Dec 30, 2026, 4:00:00", "Dec 31, 2026, 10:30:05", ">Dec 30, 2026<", ">Dec 31, 2026<"] {
        tester.assert_contains(shown);
    }
    act(&mut tester, EDIT_ACTION, "2026-12-30 08:00:00").await;
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Earlier")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, read).await,
        [
            "Earlier|1798646400|1798713005750|2461404.5|integer",
            "Late|2026-12-31 16:00:00|soon|2461405.75|text"
        ]
    );
    act(&mut tester, EDIT_ACTION, "2026-12-30 08:00:00").await;
    tester
        .form("crud:edit:form")
        .fill("fields:ends", "2026-12-30 17:00:00")
        .fill("fields:paid", "2027-01-01T00:00")
        .fill("fields:day", "2027-01-01")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, read).await[0],
        "Earlier|1798650000|1798761600000|2461406.5|integer"
    );
}

/// A key of a date or a time is found as the database holds it.
#[tokio::test]
async fn rows_are_edited_and_deleted_by_dates_in_any_form() {
    let (mut tester, pool) = shop("dates").await;
    sqlx::raw_sql(
        "insert into shift (starts, name) values ('2026-12-01T10:00:00.000Z', 'a'), (1798646400, 'b'), ('31/12/2026', 'c');
         insert into shift_note (shift_starts, text) values ('2026-12-01T10:00:00.000Z', 'first'), (1798646400, 'second');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let read = "select concat_ws('|', starts, name, typeof(starts)) from shift order by name";
    for (key, name) in [("2026-12-01T10:00:00.000Z", "a"), ("1798646400", "b"), ("31/12/2026", "c")] {
        tester.start::<shop::shift::Page>(shop::shift::Opened::default()).await;
        tester.assert_contains(&format!("data-key=\"{key}\""));
        act(&mut tester, EDIT_ACTION, key).await;
        tester
            .form("crud:edit:form")
            .fill("fields:name", &format!("{name}2"))
            .submit_with("save")
            .await;
    }
    assert_eq!(
        texts(&pool, read).await,
        [
            "2026-12-01T10:00:00.000Z|a2|text",
            "1798646400|b2|integer",
            "31/12/2026|c2|text"
        ]
    );
    tester
        .start::<shop::shift_note::Page>(shop::shift_note::Opened::default())
        .await;
    tester.assert_contains(">a2<").assert_contains(">b2<");
    act(&mut tester, EDIT_ACTION, "2").await;
    tester
        .form("crud:edit:form")
        .fill("fields:text", "still second")
        .submit_with("save")
        .await;
    let notes = "select concat_ws('|', shift_starts, text, typeof(shift_starts)) from shift_note where id = 2";
    assert_eq!(texts(&pool, notes).await, ["1798646400|still second|integer"]);
    tester
        .start::<shop::shift_note::by_shift_starts::Page>(shop::shift_note::by_shift_starts::Opened::of(&1_798_646_400))
        .await;
    tester
        .assert_contains(">still second<")
        .assert_not_contains(">first<");

    tester.start::<shop::shift::Page>(shop::shift::Opened::default()).await;
    delete(&mut tester, "31/12/2026").await;
    tester.click("crud:toolbar:new").await;
    tester
        .form("crud:edit:form")
        .fill("fields:starts", "2027-01-01 08:00:00")
        .fill("fields:name", "d")
        .submit_with("save")
        .await;
    assert_eq!(
        texts(&pool, read).await,
        [
            "2026-12-01T10:00:00.000Z|a2|text",
            "1798646400|b2|integer",
            "2027-01-01 08:00:00|d|text"
        ]
    );
}

#[tokio::test]
async fn lists_are_searched_and_the_films_of_a_language_listed() {
    let (mut tester, _pool) = shop("lists").await;
    tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
    tester
        .form("crud:toolbar:search")
        .fill("text", "0% w")
        .submit_with("find")
        .await;
    tester.assert_contains(">100% Wolf<").assert_not_contains(">Alien<");
    tester
        .start::<shop::film::by_language_id::Page>(shop::film::by_language_id::Opened::of(&1))
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(">Alien<")
        .assert_not_contains(">100% Wolf<");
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
async fn every_list_exports_the_rows_its_search_keeps_and_the_values_of_another_type() {
    let (mut tester, pool) = shop("export").await;
    sqlx::raw_sql(
        "insert into import_log (line) values ('started'), ('stopped');
         insert into Film (Title, language_id, release_year, rental_rate, in_stock) values ('Odd', 1, 'soon', 'free', 7);
         insert into rental (film_id, rented_at, day) values (1, '2026-12-24 10:30:00', '2026-12-25');",
    )
    .execute(&pool)
    .await
    .unwrap();
    tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
    let csv = exported(&mut tester, "film").await;
    assert_eq!(csv.lines().count(), 4, "{csv}");
    for value in ["English", "2.99", "1979", "20:30:00", "true", "false", "soon", "free", "7"] {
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
    assert!(
        csv.contains("\"Alien\",\"2026-12-24T10:30:00\",\"\",\"2026-12-25\""),
        "{csv}"
    );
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
async fn a_table_that_changed_has_no_page() {
    let pool = common::shop("drift").await;
    assert_eq!(shop_admin::drift(&pool).await.unwrap(), []);
    sqlx::raw_sql("drop view stale; alter table rental drop column day")
        .execute(&pool)
        .await
        .unwrap();
    let drift = shop_admin::drift(&pool).await.unwrap();
    let changes: Vec<String> = drift.iter().map(ToString::to_string).collect();
    assert_eq!(changes, ["shop.rental: column day is gone"]);
}

#[tokio::test]
async fn a_value_whose_type_has_no_field_is_shown_and_left_as_it_is() {
    let (mut tester, pool) = shop("shown").await;
    sqlx::raw_sql(
        "update Film set poster = zeroblob(1536) where FilmId = 1;
         insert into badge (name, photo) values ('Ana', x'010203');",
    )
    .execute(&pool)
    .await
    .unwrap();
    tester.start::<shop::film::Page>(shop::film::Opened::default()).await;
    tester.assert_status(StatusCode::OK).assert_contains(">1.5 KB<");
    tester.start::<shop::badge::Page>(shop::badge::Opened::default()).await;
    // Its photograph is required, and no form writes it.
    tester
        .assert_status(StatusCode::OK).assert_contains(">3 B<")
        .assert_contains(EDIT_ACTION)
        .assert_invisible("crud:toolbar:new");

    act(&mut tester, EDIT_ACTION, "1").await;
    tester.assert_contains("<output");
    tester
        .form("crud:edit:form")
        .fill("fields:name", "Ana Lopez")
        .submit_with("save")
        .await;
    assert_eq!(texts(&pool, "select name || ' ' || hex(photo) from badge").await, ["Ana Lopez 010203"]);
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
async fn a_view_is_saved_for_its_user_or_shared_and_shows_its_reader_no_more_than_the_list_does() {
    let (mut ana, pool) = shop("views").await;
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
    let mut dan = user("dan", "[roles.dan]\n\"shop.Film\" = [\"read\"]").await;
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
async fn a_list_is_drawn_and_grouped_by_its_columns_with_the_sums_of_its_amounts() {
    let (mut tester, pool) = shop("charts").await;
    sqlx::raw_sql(
        "update language set name = 'Latin' where language_id = 1;
         insert into Film (Title, language_id, rental_rate) values ('Up', 1, 3);",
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
    let rights = Rights::new("[roles.dan]\n\"shop.Film\" = [\"read\"]", "dan:dan:secret").unwrap();
    let mut dan = Tester::new(builder(&pool, rights, &[], Mode::Development).build());
    dan.start::<sign_in::Page>(()).await;
    let form = dan.form("sign_in").fill("name", "dan").fill("password", "secret");
    form.submit().await;
    dan.start::<shop::film::Page>(shop::film::Opened::default()).await;
    chart(&mut dan, "language_id", "count").await;
    assert_eq!(drawn(&dan), ["1: 2", "2: 1"]);
    dan.assert_not_contains("Latin");
}
