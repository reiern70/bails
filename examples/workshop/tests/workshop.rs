//! The workshop, driven by the tester, with the client and without it: the reserve links carry their attributes, a
//! reservation reads the visitor's time zone typed and refuses one that is none, a full session's link is disabled,
//! the clock ticks, the page says what the browser told of itself, and the sign-up form checks what is typed as it
//! goes and takes it when it is sent. What the client does with the attributes, the indicator and the page script's
//! parameters, is tested in a real Chromium by `bails-browser-tests`.

use std::time::{Duration, UNIX_EPOCH};

use bails::Mode;
use bails::ajax::{AJAX_ATTRIBUTE, TIMER_ATTRIBUTE};
use bails::client_info::CLIENT_INFO_EVENT;
use bails::head::{HeadItem, HeadKind};
use bails_test::{StatusCode, Tester};
use workshop::{FORM_STYLE, SCRIPT, SEATS, STYLE, THEME_COLOR, WorkshopPage, clock};

async fn started() -> Tester {
    let mut tester = Tester::new(workshop::app(Mode::Development));
    tester.start::<WorkshopPage>(()).await;
    tester
}

#[tokio::test]
async fn each_session_has_its_seats_and_a_link_whose_calls_show_an_indicator_and_send_the_time_zone() {
    let tester = started().await;

    tester
        .assert_text("page:morning:left", &SEATS.to_string())
        .assert_text("page:afternoon:left", &SEATS.to_string())
        .assert_text("page:said", "No seat reserved yet.")
        .assert_attribute(
            "page:morning:reserve",
            AJAX_ATTRIBUTE,
            r#"{"click":{"dep":["zone"],"i":"reserving-morning"}}"#,
        )
        .assert_attribute(
            "page:afternoon:reserve",
            AJAX_ATTRIBUTE,
            r#"{"click":{"dep":["zone"],"i":"reserving-afternoon"}}"#,
        );
    assert!(
        tester
            .html()
            .contains(&format!("<script type=\"module\" src=\"{}\"", SCRIPT.url()))
    );
    assert!(
        tester
            .html()
            .contains("<span class=\"busy\" id=\"reserving-morning\" role=\"status\" hidden>")
    );
}

#[tokio::test]
async fn the_application_gives_the_page_its_metas_and_moves_its_script_to_the_end_of_the_body() {
    let mut tester = started().await;

    let head = tester.head();
    assert_eq!(
        head,
        [
            HeadItem::meta(
                "description",
                "Rust on the web: two sessions of a workshop, a seat reserved in a click"
            ),
            HeadItem::meta("theme-color", THEME_COLOR),
            HeadItem::style(STYLE.url()),
            HeadItem::style(FORM_STYLE.url()),
            HeadItem::script(SCRIPT.url()).at_body_end(),
        ]
    );
    let html = tester.html();
    assert!(html.find(SCRIPT.url()) > html.find("</head>"), "{html}");

    tester
        .fire_with("page:morning:reserve", "click", &[("zone", "Europe/Madrid")])
        .await;

    assert_eq!(
        tester.ajax_answer().unwrap().head,
        head[..2],
        "an answer brings the application's items, which the page has"
    );
    assert_eq!(tester.head(), head);
}

#[tokio::test]
async fn in_production_the_page_writes_its_two_style_sheets_as_one() {
    let mut tester = Tester::new(workshop::app(Mode::Production));
    tester.start::<WorkshopPage>(()).await;

    let styles: Vec<HeadItem> = tester
        .head()
        .into_iter()
        .filter(|item| item.kind == HeadKind::Style)
        .collect();
    assert_eq!(styles.len(), 1, "{styles:?}");
    assert!(styles[0].url.starts_with("/_bails/workshop/site-"), "{styles:?}");
    let sheet = tester.fetch_url(styles[0].url.clone()).await;
    assert_eq!(sheet.status(), StatusCode::OK);
    assert_eq!(
        sheet.bytes(),
        [STYLE.bytes(), b"\n", FORM_STYLE.bytes(), b"\n"].concat()
    );
}

#[tokio::test]
async fn a_reservation_says_when_the_reminder_goes_in_the_visitor_s_time_zone() {
    let mut tester = started().await;

    tester
        .fire_with("page:morning:reserve", "click", &[("zone", "Europe/Madrid")])
        .await;

    tester
        .assert_updated("page:morning")
        .assert_text("page:morning:left", "11")
        .assert_text("page:afternoon:left", "12")
        .assert_text(
            "page:said",
            "A seat is yours in the morning session. The reminder goes the day before, at 9:00 your time, Europe/Madrid.",
        );

    // A call without it, from a page whose script did not load, says the workshop's time.
    tester.click("page:afternoon:reserve").await;
    tester.assert_text("page:afternoon:left", "11").assert_text(
        "page:said",
        "A seat is yours in the afternoon session. The reminder goes the day before, at 9:00 the workshop's time.",
    );
}

#[tokio::test]
async fn a_time_zone_that_is_none_fails_the_call_as_a_bad_request() {
    for zone in ["Europe/Madrid<script>", "", &"A".repeat(65)] {
        let mut tester = started().await;

        tester
            .fire_with("page:morning:reserve", "click", &[("zone", zone)])
            .await;

        tester
            .assert_status(StatusCode::BAD_REQUEST)
            .assert_contains("the parameter `zone` is no workshop::Zone");
        tester.start::<WorkshopPage>(()).await;
        tester.assert_text("page:morning:left", "12");
    }
}

#[tokio::test]
async fn a_full_session_s_link_is_disabled() {
    let mut tester = started().await;

    for _ in 0..SEATS {
        tester.click("page:morning:reserve").await;
    }

    tester
        .assert_text("page:morning:left", "0")
        .assert_attribute("page:morning:reserve", "aria-disabled", "true");
}

#[tokio::test]
async fn without_javascript_the_links_reserve_as_links() {
    let mut tester = started().await;
    tester.set_javascript(false);

    tester.click("page:afternoon:reserve").await;

    tester.assert_text("page:afternoon:left", "11").assert_text(
        "page:said",
        "A seat is yours in the afternoon session. The reminder goes the day before, at 9:00 the workshop's time.",
    );
}

#[tokio::test]
async fn the_page_says_what_the_browser_told_of_itself() {
    let mut tester = started().await;
    tester.assert_text("page:browser", "Your browser has told nothing of itself yet.");

    tester
        .fire_with(
            "page:browser",
            CLIENT_INFO_EVENT,
            &[
                ("time-zone", "Europe/Madrid"),
                ("language", "es-ES"),
                ("language", "en"),
                ("language", "ca"),
                ("window-width", "1280"),
                ("window-height", "720"),
                ("dark", "true"),
            ],
        )
        .await;

    tester.assert_updated("page:browser").assert_text(
        "page:browser",
        "Your browser told of the time zone Europe/Madrid, the languages es-ES, en and ca, a window of 1280 × 720, \
         a dark scheme.",
    );
    tester.fire_with("page:browser", CLIENT_INFO_EVENT, &[]).await;
    tester.assert_text("page:browser", "Your browser told nothing of itself.");
}

#[tokio::test]
async fn the_clock_renders_itself_again_every_second() {
    let mut tester = started().await;
    tester.assert_attribute("page:clock", TIMER_ATTRIBUTE, "1000");

    tester.fire("page:clock", "timer").await;

    tester.assert_updated("page:clock");
    let shown = tester.element("page:clock").expect("the clock shows").text().to_owned();
    assert_eq!(shown.len(), "00:00:00 UTC".len(), "{shown}");
    assert!(shown.ends_with(" UTC"), "{shown}");
}

#[test]
fn the_clock_tells_the_time_of_day_in_utc() {
    assert_eq!(clock(UNIX_EPOCH), "00:00:00 UTC");
    assert_eq!(
        clock(UNIX_EPOCH + Duration::from_secs(86_400 * 3 + 13 * 3600 + 5 * 60 + 9)),
        "13:05:09 UTC"
    );
}

#[tokio::test]
async fn the_sign_up_form_checks_what_is_typed_as_it_goes_and_takes_it_when_it_is_sent() {
    let mut tester = started().await;
    tester.assert_attribute(
        "page:signup",
        AJAX_ATTRIBUTE,
        r#"{"input":{"tr":{"d":300,"p":true},"f":true}}"#,
    );

    tester.form("page:signup").fill("name", "A").validate().await;
    tester
        .assert_updated("page:signup")
        .assert_feedback(
            "page:signup:feedback",
            &[
                "Your name must be between 2 and 40 characters long.",
                "Your Rust is required.",
                "What you want to learn is required.",
            ],
        )
        .assert_value("page:signup:name", "A")
        .assert_attribute("page:signup:level", "aria-invalid", "true");

    tester
        .form("page:signup")
        .fill("name", "Ana")
        .select("level", "Some Rust")
        .select_many("topics", &["Async", "Ownership"])
        .validate()
        .await;
    tester.assert_feedback("page:signup:feedback", &[]);

    tester
        .form("page:signup")
        .fill("name", "Ana")
        .select("level", "Some Rust")
        .select_many("topics", &["Async", "Ownership"])
        .submit_with("send")
        .await;
    tester.assert_feedback(
        "page:signup:feedback",
        &["Thank you, Ana: see you at the workshop, ready for ownership, async."],
    );
}

#[tokio::test]
async fn the_note_says_how_many_characters_are_left_as_it_is_typed() {
    let mut tester = started().await;
    tester.assert_text("page:signup:left", "140 characters left");

    tester
        .fire_with("page:signup:note", "input", &[("note", "Ownership, please")])
        .await;
    tester
        .assert_updated("page:signup:left")
        .assert_text("page:signup:left", "123 characters left");

    let long = "x".repeat(141);
    tester
        .fire_with("page:signup:note", "input", &[("note", long.as_str())])
        .await;
    tester.assert_updated("page:signup:feedback").assert_feedback(
        "page:signup:feedback",
        &["The note must be at most 140 characters long."],
    );
}
