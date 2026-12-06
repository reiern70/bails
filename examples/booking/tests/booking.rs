//! The booking form, driven by the tester: its inputs, the choices of its guests, a booking, a refused one, the
//! pickup told by Ajax, another theme and another look by Ajax, a look or a theme of another framework, which loads the
//! page anew with the framework's style sheet, the form without the client, and all of it in English, Spanish, French
//! and German.

use antilia_widgets::look::LOOK_ATTRIBUTE;
use antilia_widgets::{Look, Theme};
use bails::Mode;
use bails_test::Tester;
use booking::{BookingPage, texts};
use http::header::ACCEPT_LANGUAGE;

async fn booking() -> Tester {
    let mut tester = Tester::new(booking::app(Mode::Development));
    tester.start::<BookingPage>(()).await;
    tester
}

/// The classes of the page's `<body>` under `theme` and in `look`.
fn classes(theme: &Theme, look: &Look) -> String {
    format!("{} {}", theme.classes(), look.element_classes())
}

/// The style sheets the page has, by their URLs, in their order.
fn sheets(tester: &Tester) -> Vec<String> {
    tester
        .head()
        .into_iter()
        .map(|item| item.url.to_string())
        .filter(|url| url.ends_with(".css"))
        .collect()
}

/// Whether the page has the framework's style sheet `name`, and as its first.
fn first_sheet(tester: &Tester, name: &str) -> bool {
    sheets(tester)
        .first()
        .is_some_and(|url| url.starts_with(&format!("/_bails/frameworks/{name}-")))
}

/// Whether the last event's Ajax answer loaded the page anew, instead of updating it.
fn loaded_anew(tester: &Tester) -> bool {
    tester.ajax_answer().expect("an Ajax answer").redirect.is_some()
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

    // The server draws them all (#229).
    for (path, widget) in [
        ("page:form:country", "data-antilia-dropdown"),
        ("page:form:room", "data-antilia-dropdown"),
        ("page:form:extras", "data-antilia-dropdown"),
        ("page:form:guest", "data-antilia-autocomplete"),
        ("page:form:companions", "data-antilia-autocomplete"),
        ("page:form:wishes", "data-antilia-autocomplete"),
        ("page:form:arrival", "data-antilia-datepicker"),
        ("page:form:pickup", "data-antilia-datepicker"),
    ] {
        tester
            .assert_attribute(path, widget, "")
            .assert_no_attribute(path, "data-antilia");
    }
    tester
        .assert_values("page:form:extras", &["breakfast"])
        .assert_contains(r#"<optgroup label="Asia"><option value="JP">Japan</option>"#)
        .assert_contains(r#"<option value="sea">Sea suite</option>"#)
        .assert_text("page:summary", "Nothing yet.");
    tester
        .assert_attribute("page:form:arrival", "data-min", "2027-01-01")
        .assert_contains(r#"min="2027-01-01" id="bails-page:form:arrival-control" name="arrival""#)
        .assert_attribute("page:form:pickup", "data-step", "15");
}

#[tokio::test]
async fn the_guests_are_found_as_the_user_types_regardless_of_case_and_accents() {
    let mut tester = booking().await;
    let url = tester
        .element("page:form:guest")
        .and_then(|guest| guest.attribute("data-url").map(str::to_owned))
        .expect("the auto-complete has the URL of its choices");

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
        .select("room", "sea")
        .select_many("extras", &["breakfast", "spa"])
        .fill("arrival", "2027-02-14")
        .fill("pickup", "2027-02-14T09:30")
        .fill("wishes", r#"["Sea view","Late dinner"]"#)
        .submit_with("book")
        .await;

    tester.assert_feedback("page:messages", &["Booked."]).assert_text(
        "page:summary",
        "Mariana Paz; with Luis Mora; from Panama; in the Sea suite; arriving February 14, 2027; picked up 2/14/2027, 9:30 AM; \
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
                "Guest must be one of the choices.",
                "Country is required.",
                "Arrival must be 01/01/2027 or later.",
            ],
        )
        .assert_text("page:summary", "Nothing yet.")
        .assert_value("page:form:arrival", "2026-12-24")
        .assert_contains(
            r#"class="antilia-datepicker-native bails-invalid" aria-invalid="true" bails:path="page:form:arrival">"#,
        );
}

#[tokio::test]
async fn an_arrival_that_is_no_iso_date_is_refused_with_an_example() {
    let mut tester = booking().await;

    // Refused by the converter, by the date picker's strict reading, and as longer than any date.
    let long = format!("2027-01-05{}", "é".repeat(40));
    for sent in ["01/05/2027", "0000-01-01", long.as_str()] {
        tester.form("page:form").fill("arrival", sent).submit_with("book").await;
        tester.assert_feedback(
            "page:messages",
            &[
                "Guest is required.",
                "Country is required.",
                "Arrival must be a date, such as 2026-12-31.",
            ],
        );
    }
}

#[tokio::test]
async fn the_pickup_tells_the_summary_at_once() {
    let mut tester = booking().await;

    tester
        .fire_with("page:form:pickup", "change", &[("pickup", "2027-03-01T18:45")])
        .await;

    tester
        .assert_updated("page:summary")
        .assert_text("page:summary", "picked up 3/1/2027, 6:45 PM; extras: Breakfast");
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
        "Ana Pérez; from Spain; arriving January 1, 2027; extras: Breakfast; wishes: Crib, Quiet room",
    );
}

#[tokio::test]
async fn another_theme_updates_the_page_by_ajax_and_leaves_the_inputs_as_they_were() {
    let mut tester = booking().await;
    tester.assert_attribute("page", "class", &classes(&Theme::BROWSER, &Look::ANTILIA));
    let arrival = tester.element("page:form:arrival").unwrap().html().to_owned();
    let country = tester.element("page:form:country").unwrap().html().to_owned();

    tester
        .assert_contains("<option value=\"navy\">")
        .assert_contains("<option value=\"bootstrap-dark\">");

    tester
        .fire_with("page:theme", "change", &[("page:theme", "dark")])
        .await;

    tester
        .assert_updated("page")
        .assert_attribute("page", "class", &classes(&Theme::DARK, &Look::ANTILIA))
        .assert_value("page:theme", "dark");
    assert!(
        tester.ajax_answer().expect("an Ajax answer").redirect.is_none(),
        "the page is not loaded again"
    );
    assert_eq!(
        tester.element("page:form:country").unwrap().html(),
        country,
        "the drop-down the server draws is written as it was"
    );
    assert_eq!(
        tester.element("page:form:arrival").unwrap().html(),
        arrival,
        "the date picker the server draws is written as it was"
    );
}

#[tokio::test]
async fn a_look_of_a_framework_loads_the_page_anew_with_the_frameworks_sheet_first() {
    let mut tester = booking().await;
    assert!(
        !sheets(&tester).iter().any(|url| url.contains("/frameworks/")),
        "Antilia's look needs no framework: {:?}",
        sheets(&tester)
    );
    tester.assert_attribute("page", LOOK_ATTRIBUTE, "antilia");

    // Bootstrap's look: the page loads anew, with Bootstrap's sheet before every other, and its bridge to the widgets.
    tester
        .fire_with("page:look", "change", &[("page:look", "bootstrap")])
        .await;
    assert!(loaded_anew(&tester), "Bootstrap's sheet goes before the others");
    tester
        .assert_attribute("page", "class", &classes(&Theme::BROWSER, &Look::BOOTSTRAP))
        .assert_attribute("page", LOOK_ATTRIBUTE, "bootstrap")
        .assert_no_attribute("page", "data-bs-theme")
        .assert_value("page:look", "bootstrap");
    assert!(first_sheet(&tester, "bootstrap.min"), "{:?}", sheets(&tester));
    assert!(
        sheets(&tester)
            .iter()
            .any(|url| url.contains("/widgets/look-bootstrap-"))
    );

    // A dark theme in the same look needs the same framework: an Ajax update, with Bootstrap's dark mode.
    tester
        .fire_with("page:theme", "change", &[("page:theme", "dark")])
        .await;
    assert!(!loaded_anew(&tester), "the frameworks stay");
    tester
        .assert_updated("page")
        .assert_attribute("page", "data-bs-theme", "dark")
        .assert_attribute("page", "class", &classes(&Theme::DARK, &Look::BOOTSTRAP));

    // Back to Antilia's look: the page loads anew, without Bootstrap's sheet.
    tester
        .fire_with("page:look", "change", &[("page:look", "antilia")])
        .await;
    assert!(loaded_anew(&tester), "Bootstrap's sheet goes away");
    tester
        .assert_attribute("page", LOOK_ATTRIBUTE, "antilia")
        .assert_no_attribute("page", "data-bs-theme");
    assert!(
        !sheets(&tester).iter().any(|url| url.contains("/frameworks/")),
        "no framework's sheet is left: {:?}",
        sheets(&tester)
    );

    // daisyUI's look brings daisyUI's sheet.
    tester
        .fire_with("page:look", "change", &[("page:look", "daisyui")])
        .await;
    assert!(loaded_anew(&tester));
    assert!(first_sheet(&tester, "daisyui"), "{:?}", sheets(&tester));
}

#[tokio::test]
async fn a_theme_of_bootstraps_colors_brings_bootstraps_sheet_in_any_look() {
    let mut tester = booking().await;
    tester
        .fire_with("page:theme", "change", &[("page:theme", "bootstrap-dark")])
        .await;
    assert!(loaded_anew(&tester), "Bootstrap's sheet goes before the others");
    tester
        .assert_attribute("page", "data-bs-theme", "dark")
        .assert_attribute("page", LOOK_ATTRIBUTE, "antilia");
    assert!(first_sheet(&tester, "bootstrap.min"), "{:?}", sheets(&tester));

    // Bootstrap's look under it needs the same framework: an Ajax update, which adds the look's bridge to the widgets.
    tester
        .fire_with("page:look", "change", &[("page:look", "bootstrap")])
        .await;
    assert!(!loaded_anew(&tester), "the frameworks stay");
    tester.assert_attribute("page", LOOK_ATTRIBUTE, "bootstrap");
    assert!(
        sheets(&tester)
            .iter()
            .any(|url| url.contains("/widgets/look-bootstrap-"))
    );
}

#[tokio::test]
async fn the_booking_speaks_english_spanish_french_and_german() {
    for (language, title, asia, room, nothing, refused, booked, summary) in [
        (
            "en",
            "Booking",
            r#"<optgroup label="Asia"><option value="JP">Japan</option>"#,
            r#"<option value="sea">Sea suite</option>"#,
            "Nothing yet.",
            [
                "Guest must be one of the choices.",
                "Country is required.",
                "Arrival must be 01/01/2027 or later.",
            ],
            "Booked.",
            "Ana Pérez; from Spain; in the Sea suite; arriving January 1, 2027; extras: Breakfast",
        ),
        (
            "es",
            "Reserva",
            r#"<optgroup label="Asia"><option value="JP">Japón</option>"#,
            r#"<option value="sea">Suite con vista al mar</option>"#,
            "Nada todavía.",
            [
                "Elija el huésped entre las opciones.",
                "Falta el país.",
                "Para la llegada, lo más pronto es el 01/01/2027.",
            ],
            "Reserva hecha.",
            "Ana Pérez; de España; habitación: Suite con vista al mar; llega el 1 de enero de 2027; extras: Desayuno",
        ),
        (
            "fr",
            "Réservation",
            r#"<optgroup label="Asie"><option value="JP">Japon</option>"#,
            r#"<option value="sea">Suite vue mer</option>"#,
            "Rien pour l’instant.",
            [
                "Choisissez le client parmi les choix proposés.",
                "Indiquez le pays.",
                "Pour l’arrivée, le plus tôt est le 01/01/2027.",
            ],
            "Réservation faite.",
            // The tester's text collapses white space, the no-break spaces of French too.
            "Ana Pérez; pays : Espagne; chambre : Suite vue mer; arrivée le 1 janvier 2027; suppléments : Petit-déjeuner",
        ),
        (
            "de",
            "Buchung",
            r#"<optgroup label="Asien"><option value="JP">Japan</option>"#,
            r#"<option value="sea">Suite mit Meerblick</option>"#,
            "Noch nichts.",
            [
                "Bitte wählen Sie den Gast aus den Vorschlägen.",
                "Bitte geben Sie das Land an.",
                "Für die Ankunft ist der früheste Tag der 01.01.2027.",
            ],
            "Gebucht.",
            "Ana Pérez; aus Spanien; Zimmer: Suite mit Meerblick; Ankunft am 1. Januar 2027; Extras: Frühstück",
        ),
    ] {
        let mut tester = Tester::new(booking::app(Mode::Development));
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<BookingPage>(()).await;
        tester
            .assert_contains(&format!("<html lang=\"{language}\">"))
            .assert_contains(&format!("<title>{title}</title>"))
            .assert_contains(asia)
            .assert_contains(room)
            .assert_text("page:summary", nothing);

        tester
            .form("page:form")
            .fill("guest", r#"["99"]"#)
            .fill("arrival", "2026-12-24")
            .submit_with("book")
            .await;
        tester.assert_feedback("page:messages", &refused);

        tester
            .form("page:form")
            .fill("guest", r#"["1"]"#)
            .select("country", "ES")
            .select("room", "sea")
            .fill("arrival", "2027-01-01")
            .submit_with("book")
            .await;
        tester
            .assert_feedback("page:messages", &[booked])
            .assert_text("page:summary", summary);
    }
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}
