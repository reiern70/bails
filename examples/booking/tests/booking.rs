//! The booking form, driven by the tester: its inputs, the choices of its guests, a booking, a refused one, the
//! pickup told by Ajax, another look by Ajax, and the form without the client.

use antilia_widgets::Theme;
use bails::Mode;
use bails_test::Tester;
use booking::BookingPage;

/// The version of the widget at `path`.
#[track_caller]
fn version(tester: &Tester, path: &str) -> String {
    let element = tester.element(path).unwrap_or_else(|| panic!("no {path}"));
    element
        .attribute("data-bails-widget")
        .expect("a widget's version")
        .to_owned()
}

async fn booking() -> Tester {
    let mut tester = Tester::new(booking::app(Mode::Development));
    tester.start::<BookingPage>(()).await;
    tester
}

/// The options of the input at `path`, as JSON.
fn options(tester: &Tester, path: &str) -> serde_json::Value {
    let element = tester.element(path).expect("the input is there");
    serde_json::from_str(
        element
            .attribute("data-antilia-options")
            .expect("the input has options"),
    )
    .unwrap()
}

/// The token of the page's state.
fn state(tester: &Tester) -> String {
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let html = tester.html();
    let start = html.find(META).expect("the page has its state") + META.len();
    let end = start + html[start..].find('"').expect("the meta element ends");
    html[start..end].to_owned()
}

#[tokio::test]
async fn the_form_has_each_input_of_advanced_widgets() {
    let tester = booking().await;

    for (path, widget) in [
        ("page:form:guest", "autocomplete"),
        ("page:form:companions", "autocomplete"),
        ("page:form:country", "dropdown"),
        ("page:form:room", "dropdown"),
        ("page:form:extras", "dropdown"),
        ("page:form:arrival", "date-picker"),
        ("page:form:pickup", "date-picker"),
        ("page:form:wishes", "chips"),
    ] {
        tester.assert_attribute(path, "data-antilia", widget);
    }
    tester
        .assert_values("page:form:extras", &["Breakfast"])
        .assert_contains(r#"<optgroup label="Asia"><option value="JP">Japan</option>"#)
        .assert_contains(r#"<option value="Sea suite">Sea suite</option>"#)
        .assert_text("page:summary", "Nothing yet.");
    assert_eq!(options(&tester, "page:form:arrival")["min"], "2027-01-01");
    assert_eq!(options(&tester, "page:form:pickup")["minuteStep"], 15);
}

#[tokio::test]
async fn the_guests_are_found_as_the_user_types_regardless_of_case_and_accents() {
    let mut tester = booking().await;
    let url = options(&tester, "page:form:guest")["url"].as_str().unwrap().to_owned();

    let fetched = tester.fetch_url(format!("{url}&s={}&term=OSCAR", state(&tester))).await;

    assert_eq!(fetched.text(), r#"[{"id":"19","label":"Óscar Romero"}]"#);
}

#[tokio::test]
async fn a_booking_writes_what_each_input_converted() {
    let mut tester = booking().await;

    tester
        .form("page:form")
        .fill("guest", r#"[{"id":"16","label":"Mariana Paz"}]"#)
        .fill("companions", r#"["15"]"#)
        .select("country", "PA")
        .select("room", "Sea suite")
        .select_many("extras", &["Breakfast", "Spa"])
        .fill("arrival", "2027-02-14")
        .fill("pickup", "2027-02-14T09:30")
        .fill("wishes", r#"["Sea view","Late dinner"]"#)
        .submit_with("book")
        .await;

    tester.assert_feedback("page:messages", &["Booked."]).assert_text(
        "page:summary",
        "Mariana Paz; with Luis Mora; from Panamá; in the Sea suite; arriving 2027-02-14; picked up 2027-02-14 09:30; \
         extras: Breakfast, Spa; wishes: Sea view, Late dinner",
    );
}

#[tokio::test]
async fn a_refused_booking_shows_the_errors_on_the_inputs() {
    let mut tester = booking().await;

    tester
        .form("page:form")
        .fill("guest", r#"["99"]"#)
        .fill("arrival", "2026-12-24")
        .submit_with("book")
        .await;

    tester
        .assert_feedback(
            "page:messages",
            &[
                "guest must be one of the choices.",
                "country is required.",
                "arrival must be at least 2027-01-01.",
            ],
        )
        .assert_text("page:summary", "Nothing yet.")
        .assert_value("page:form:arrival", "2026-12-24")
        .assert_contains(r#"aria-invalid="true" class="bails-invalid" bails:path="page:form:arrival">"#);
}

#[tokio::test]
async fn the_pickup_tells_the_summary_at_once() {
    let mut tester = booking().await;

    tester
        .fire_with("page:form:pickup", "change", &[("pickup", "2027-03-01T18:45")])
        .await;

    tester
        .assert_updated("page:summary")
        .assert_text("page:summary", "picked up 2027-03-01 18:45; extras: Breakfast");
}

#[tokio::test]
async fn the_form_works_without_the_client() {
    let mut tester = booking().await;
    tester.set_javascript(false);

    tester
        .form("page:form")
        .fill("guest", "1")
        .select("country", "ES")
        .fill("arrival", "2027-01-01")
        .fill("wishes", "Crib, Quiet room")
        .submit_with("book")
        .await;

    tester.assert_feedback("page:messages", &["Booked."]).assert_text(
        "page:summary",
        "Ana Pérez; from España; arriving 2027-01-01; extras: Breakfast; wishes: Crib, Quiet room",
    );
}

#[tokio::test]
async fn another_theme_updates_the_page_by_ajax_and_leaves_the_inputs_as_they_were() {
    let mut tester = booking().await;
    tester.assert_attribute("page", "class", &Theme::BROWSER.classes());
    let country = version(&tester, "page:form:country");

    tester
        .assert_contains("<option value=\"navy\">")
        .assert_not_contains("<option value=\"bootstrap\"");

    tester
        .fire_with("page:theme", "change", &[("page:theme", "dark")])
        .await;

    tester
        .assert_updated("page")
        .assert_attribute("page", "class", &Theme::DARK.classes())
        .assert_value("page:theme", "dark");
    assert!(
        tester.ajax_answer().expect("an Ajax answer").redirect.is_none(),
        "the page is not loaded again"
    );
    assert_eq!(version(&tester, "page:form:country"), country);
}
