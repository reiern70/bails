//! The people rendered on the server, at `/table` (#32): the rows of the page shown in the page itself, the
//! navigation, the headers that sort them and the filter row, by Ajax, which updates the table alone, and without
//! JavaScript, by post/redirect/get. Driven with the tester, as a browser would; the browser tests click through it
//! in Chromium.

use bails::Mode;
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use people::server::{PER_PAGE, TablePage};
use people::{COUNT, app, found, person};

const TABLE: &str = "form:people";

fn at(rest: &str) -> String {
    format!("{TABLE}:{rest}")
}

async fn table() -> Tester {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<TablePage>(()).await;
    tester
}

/// The numbers of the people the page shows, in their order.
fn shown(tester: &Tester) -> Vec<u32> {
    let html = tester.html();
    let marker = format!("bails:path=\"{TABLE}:rows:");
    html.match_indices(&marker)
        .filter_map(|(at, _)| {
            let rest = &html[at + marker.len()..];
            rest[..rest.find('"')?].parse().ok()
        })
        .collect()
}

#[tokio::test]
async fn the_page_shows_the_first_twenty_people_with_the_navigation_and_the_headers() {
    let tester = table().await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text(&at("top:navigation:label"), "Showing 1 to 20 of 1000")
        .assert_text(&at("bottom:navigation:label"), "Showing 1 to 20 of 1000")
        .assert_text(&at("top:headers:name:title"), "Name")
        .assert_text(&at("top:headers:city:title"), "City")
        .assert_text(&at("rows:1:name"), &person(1).name)
        .assert_text(&at("rows:1:city"), &person(1).city)
        .assert_text(&at("rows:1:number"), "1")
        .assert_text(&at("rows:1:greet:link"), "Greet")
        .assert_attribute(&at("top:filters:name:field"), "placeholder", "Name or city")
        .assert_text("greeted", "Nobody greeted yet.")
        .assert_contains("/_bails/widgets/data-table-");
    assert_eq!(shown(&tester), (1..=20).collect::<Vec<_>>());
    assert_eq!(u64::try_from(shown(&tester).len()).unwrap(), PER_PAGE);
}

#[tokio::test]
async fn the_navigation_and_the_headers_update_the_table_alone() {
    let mut tester = table().await;

    tester.click(&at("bottom:navigation:last")).await;
    tester
        .assert_updated(TABLE)
        .assert_not_updated("greeted")
        .assert_text(&at("top:navigation:label"), "Showing 981 to 1000 of 1000");
    assert_eq!(shown(&tester), (981..=COUNT).collect::<Vec<_>>());

    tester.click(&at("top:headers:city")).await;
    let mut by_city = found("");
    by_city.sort_by(|a, b| a.city.cmp(&b.city).then(a.id.cmp(&b.id)));
    let expected: Vec<u32> = by_city.iter().take(20).map(|person| person.id).collect();
    assert_eq!(shown(&tester), expected, "by city, from the first page");

    tester.click(&at("top:headers:city")).await;
    let expected: Vec<u32> = by_city.iter().rev().take(20).map(|person| person.id).collect();
    assert_eq!(shown(&tester), expected, "by city, down");
}

#[tokio::test]
async fn the_filter_keeps_the_people_whose_name_or_city_holds_it() {
    let mut tester = table().await;

    tester
        .form("form")
        .fill("people:top:filters:name:field", "lima")
        .submit_with("people:top:filters:greet:go")
        .await;
    let lima = found("lima");
    tester.assert_updated(TABLE).assert_text(
        &at("top:navigation:label"),
        &format!("Showing 1 to 20 of {}", lima.len()),
    );
    assert_eq!(
        shown(&tester),
        lima.iter().take(20).map(|person| person.id).collect::<Vec<_>>()
    );

    tester
        .form("form")
        .fill("people:top:filters:name:field", "nobody at all")
        .submit_with("people:top:filters:greet:go")
        .await;
    tester
        .assert_text(&at("bottom:no-records"), "No Records Found")
        .assert_invisible(&at("top:navigation:label"));

    tester.form("form").submit_with("people:top:filters:greet:clear").await;
    tester
        .assert_text(&at("top:navigation:label"), "Showing 1 to 20 of 1000")
        .assert_value(&at("top:filters:name:field"), "");
}

#[tokio::test]
async fn a_row_greets_its_person() {
    let mut tester = table().await;

    tester.click(&at("rows:7:greet:link")).await;

    tester
        .assert_updated("greeted")
        .assert_text("greeted", &format!("Hello, {}!", person(7).name));
}

#[tokio::test]
async fn without_javascript_the_table_works_by_post_and_redirect() {
    let mut tester = Tester::new(app(Mode::Development));
    tester.set_javascript(false);
    tester.start::<TablePage>(()).await;

    tester.click(&at("top:navigation:next")).await;
    tester.assert_status(StatusCode::OK);
    assert!(tester.ajax_answer().is_none());
    assert_eq!(shown(&tester), (21..=40).collect::<Vec<_>>());

    tester
        .form("form")
        .fill("people:top:filters:name:field", "Tokyo")
        .submit_with("people:top:filters:greet:go")
        .await;
    let tokyo = found("tokyo");
    assert_eq!(shown(&tester)[0], tokyo[0].id, "from the first page");

    tester.click(&at(&format!("rows:{}:greet:link", tokyo[1].id))).await;
    tester.assert_text("greeted", &format!("Hello, {}!", tokyo[1].name));
}

#[tokio::test]
async fn a_row_of_another_page_is_not_there() {
    let mut tester = table().await;
    tester.assert_invisible(&at("rows:21"));

    tester.click(&at("top:navigation:next")).await;

    tester.assert_visible(&at("rows:21")).assert_invisible(&at("rows:1"));
}

#[tokio::test]
async fn the_table_speaks_english_spanish_french_and_german() {
    for (language, title, label, header, greet, search, hello) in [
        (
            "en",
            "People, rendered on the server",
            "Showing 1 to 20 of 1000",
            "City",
            "Greet",
            "Name or city",
            "Hello, {}!",
        ),
        (
            "es",
            "Personas, mostradas por el servidor",
            "Mostrando de 1 a 20 de 1000",
            "Ciudad",
            "Saludar",
            "Nombre o ciudad",
            "¡Hola, {}!",
        ),
        (
            "fr",
            "Personnes, rendues par le serveur",
            "Affichage de 1 à 20 sur 1000",
            "Ville",
            "Saluer",
            "Nom ou ville",
            "Bonjour, {} !",
        ),
        (
            "de",
            "Personen, vom Server gerendert",
            "Zeige 1 bis 20 von 1000",
            "Stadt",
            "Grüßen",
            "Name oder Stadt",
            "Hallo, {}!",
        ),
    ] {
        let mut tester = Tester::new(app(Mode::Development));
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<TablePage>(()).await;
        tester
            .assert_contains(&format!("<html lang=\"{language}\">"))
            .assert_contains(&format!("<title>{title}</title>"))
            .assert_text(&at("top:navigation:label"), label)
            .assert_text(&at("top:headers:city:title"), header)
            .assert_text(&at("rows:1:greet:link"), greet)
            .assert_attribute(&at("top:filters:name:field"), "placeholder", search);

        tester.click(&at("rows:7:greet:link")).await;
        tester.assert_text("greeted", &hello.replace("{}", &person(7).name));
    }
}
