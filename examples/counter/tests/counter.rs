//! The counter, driven with the tester as a browser would drive it: with JavaScript, which sends the clicks by Ajax,
//! and without it, which sends them by plain `POST`.

use bails::Mode;
use bails_test::{StatusCode, Tester};
use counter::{CounterPage, app, texts};
use http::header::ACCEPT_LANGUAGE;

fn tester() -> Tester {
    Tester::new(app(Mode::Development))
}

/// Asserts that the last click was answered by sending the browser to the page's new version, which it loaded whole.
#[track_caller]
fn assert_whole_page(tester: &Tester) {
    let answer = tester.ajax_answer().expect("the click went by Ajax");
    assert!(answer.updates.is_empty(), "the answer updates components");
    assert_eq!(answer.redirect.as_deref(), Some(tester.url()));
}

#[tokio::test]
async fn both_counters_start_at_zero() {
    let mut tester = tester();

    tester.start::<CounterPage>(()).await;

    tester
        .assert_status(StatusCode::OK)
        .assert_page::<CounterPage>()
        .assert_text("plain:count", "0")
        .assert_text("ajax:count", "0")
        .assert_attribute("plain:reset", "aria-disabled", "true")
        .assert_no_attribute("plain:reset", "href")
        .assert_attribute("ajax:reset", "aria-disabled", "true");
}

#[tokio::test]
async fn the_page_extends_the_examples_layout() {
    let mut tester = tester();

    tester.start::<CounterPage>(()).await;

    let html = tester.html();
    let icon = html.find(r#"<link rel="icon" href="/favicon.svg" type="image/svg+xml">"#);
    let title = html.find("<title>Counter</title>");
    let body = html.find("<body>");
    assert!(
        icon.is_some() && icon < title && title < html.find("</head>") && title < body,
        "the layout's icons, then the page's title from its <bails:head>, in the head: {html}"
    );
}

#[tokio::test]
async fn each_click_adds_one() {
    let mut tester = tester();
    tester.start::<CounterPage>(()).await;

    for _ in 0..3 {
        tester.click("plain:increment").await;
    }
    tester.click("ajax:increment").await;

    tester
        .assert_page::<CounterPage>()
        .assert_text("plain:count", "3")
        .assert_text("ajax:count", "1");
}

#[tokio::test]
async fn the_plain_counter_loads_the_page_whole() {
    let mut tester = tester();
    tester.start::<CounterPage>(()).await;

    tester.click("plain:increment").await;

    assert_whole_page(&tester);
    tester.assert_text("plain:count", "1");
}

#[tokio::test]
async fn the_ajax_counter_updates_itself_alone() {
    let mut tester = tester();
    tester.start::<CounterPage>(()).await;
    tester.click("plain:increment").await;

    tester.click("ajax:increment").await;

    tester
        .assert_updated("ajax")
        .assert_not_updated("plain")
        .assert_text("ajax:count", "1")
        .assert_no_attribute("ajax:reset", "aria-disabled")
        .assert_text("plain:count", "1");
}

#[tokio::test]
async fn the_ajax_answer_brings_the_new_version_so_a_reload_keeps_it() {
    let mut tester = tester();
    tester.start::<CounterPage>(()).await;
    let start = tester.url().to_owned();

    tester.click("ajax:increment").await.click("ajax:increment").await;
    assert_ne!(tester.url(), start);
    tester.reload().await;

    tester.assert_text("ajax:count", "2");
}

#[tokio::test]
async fn starting_again_sets_a_counter_back_to_zero() {
    let mut tester = tester();
    tester.start::<CounterPage>(()).await;
    tester.click("plain:increment").await.click("plain:increment").await;
    tester.click("ajax:increment").await;

    tester.click("plain:reset").await;
    tester
        .assert_text("plain:count", "0")
        .assert_attribute("plain:reset", "aria-disabled", "true");

    tester.click("ajax:reset").await;
    tester
        .assert_updated("ajax")
        .assert_text("ajax:count", "0")
        .assert_attribute("ajax:reset", "aria-disabled", "true");
}

#[tokio::test]
async fn without_javascript_the_ajax_counter_works_as_the_plain_one() {
    let mut tester = tester();
    tester.set_javascript(false);
    tester.start::<CounterPage>(()).await;

    tester.click("ajax:increment").await.click("ajax:increment").await;

    assert!(tester.ajax_answer().is_none());
    tester
        .assert_page::<CounterPage>()
        .assert_text("ajax:count", "2")
        .assert_text("plain:count", "0");
}

#[tokio::test]
async fn a_reload_shows_the_same_numbers() {
    let mut tester = tester();
    tester.start::<CounterPage>(()).await;
    tester.click("plain:increment").await.click("plain:increment").await;
    tester.click("ajax:increment").await;

    tester.reload().await;

    tester.assert_text("plain:count", "2").assert_text("ajax:count", "1");
}

#[tokio::test]
async fn the_back_button_shows_the_numbers_before() {
    let mut tester = tester();
    tester.start::<CounterPage>(()).await;
    tester.click("plain:increment").await;
    let one = tester.url().to_owned();
    tester.click("plain:increment").await.click("ajax:increment").await;

    tester.get(&one).await;

    tester.assert_text("plain:count", "1").assert_text("ajax:count", "0");
}

#[tokio::test]
async fn a_fresh_visit_starts_new_counters() {
    let mut tester = tester();
    tester.start::<CounterPage>(()).await;
    tester.click("plain:increment").await.click("ajax:increment").await;

    tester.start::<CounterPage>(()).await;

    tester.assert_text("plain:count", "0").assert_text("ajax:count", "0");
}

#[tokio::test]
async fn the_counter_speaks_english_spanish_french_and_german() {
    for (language, title, clicks, click, again) in [
        ("en", "Counter", "Clicks:", "Click me", "Start again"),
        ("es", "Contador", "Clics:", "Haga clic aquí", "Empezar de nuevo"),
        ("fr", "Compteur", "Clics\u{a0}:", "Cliquez ici", "Recommencer"),
        ("de", "Zähler", "Klicks:", "Hier klicken", "Von vorn"),
    ] {
        let mut tester = tester();
        tester.set_header(ACCEPT_LANGUAGE, language);

        tester.start::<CounterPage>(()).await;

        tester
            .assert_contains(&format!("<html lang=\"{language}\">"))
            .assert_contains(&format!("<title>{title}</title>"))
            .assert_contains(&format!("<h1>{title}</h1>"))
            .assert_contains(&format!("<p>{clicks} <strong "))
            .assert_text("plain:increment", click)
            .assert_text("ajax:reset", again);
    }
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}
