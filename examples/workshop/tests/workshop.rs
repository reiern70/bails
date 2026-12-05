//! The workshop, driven by the tester, with the client and without it: the reserve links carry their attributes, a
//! reservation reads the visitor's time zone typed and refuses one that is none, and a full session's link is
//! disabled. What the client does with the attributes, the indicator and the page script's parameters, is tested in a
//! real Chromium by `bails-browser-tests`.

use bails::Mode;
use bails::ajax::AJAX_ATTRIBUTE;
use bails_test::{StatusCode, Tester};
use workshop::{SCRIPT, SEATS, WorkshopPage};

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
