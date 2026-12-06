//! The inputs of Advanced Widgets as form fields (#64): the drop-down of one choice and of several, which the server
//! draws (#229), the date picker and the chips. Each writes its wrapper around the form control the form sends, with
//! the texts of the page's language; converts and checks its input when the form is submitted, with or without the
//! client, and by Ajax when it changes; and shows its errors on its control.

use antilia_widgets::{Chips, DatePicker, Dropdown, MultiDropdown, WidgetTextsExt, WidgetsExt};
use bails::form::{Length, Range, ValidationError};
use bails::{
    App, Button, Component, ComponentExt, FeedbackPanel, Form, HeadKind, Label, Mode, Page, PageContext, Result, Texts,
    lens, template,
};
use bails_test::Tester;
use chrono::{NaiveDate, NaiveDateTime};
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Country {
    code: String,
    name: String,
    continent: String,
}

fn country(code: &str, name: &str, continent: &str) -> Country {
    Country {
        code: code.into(),
        name: name.into(),
        continent: continent.into(),
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Trip {
    country: Option<Country>,
    extras: Vec<String>,
    leaves: Option<NaiveDate>,
    returns: Option<NaiveDateTime>,
    tags: Vec<String>,
    colors: Vec<String>,
    changes: u32,
}

/// None, then two countries of America and one of Europe.
fn countries(_: &Trip) -> Vec<Option<Country>> {
    vec![
        None,
        Some(country("PA", "Panamá", "America")),
        Some(country("CR", "Costa Rica", "America")),
        Some(country("ES", "España", "Europe")),
    ]
}

fn first_day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()
}

#[template("templates/trip.html")]
struct TripView;

struct TripPage;

impl Page for TripPage {
    type Params = ();
    type State = Trip;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Trip> {
        Ok(Trip {
            extras: vec!["Insurance".into()],
            tags: vec!["beach".into()],
            ..Trip::default()
        })
    }

    fn build(_trip: &Trip) -> Box<dyn Component<Trip>> {
        Box::new(TripView {
            country_shown: Label::new(|trip: &Trip| trip.country.as_ref().map_or("", |c| &c.name).to_owned()),
            extras_shown: Label::new(|trip: &Trip| trip.extras.join(", ")),
            leaves_shown: Label::new(|trip: &Trip| trip.leaves.map(|day| day.to_string()).unwrap_or_default()),
            returns_shown: Label::new(|trip: &Trip| {
                format!(
                    "{} ({} changes)",
                    trip.returns.map(|at| at.to_string()).unwrap_or_default(),
                    trip.changes
                )
            })
            .with_markup_id(),
            tags_shown: Label::new(|trip: &Trip| trip.tags.join(", ")),
            colors_shown: Label::new(|trip: &Trip| trip.colors.join(", ")),
            messages: FeedbackPanel::new(),
            form: Form::new(trip_view::Form {
                country: Dropdown::new(lens!(Trip => country), countries)
                    .renderer((
                        |c: &Option<Country>| c.as_ref().map_or("", |c| &c.code).to_owned(),
                        |c: &Option<Country>| c.as_ref().map_or("", |c| &c.name).to_owned(),
                    ))
                    .groups(|c: &Option<Country>| c.as_ref().map(|c| c.continent.clone()))
                    .required(),
                extras: MultiDropdown::new(lens!(Trip => extras), |_: &Trip| {
                    vec!["Insurance".to_owned(), "Car".to_owned(), "Guide".to_owned()]
                }),
                leaves: DatePicker::new(lens!(Trip => leaves))
                    .required()
                    .validator(Range::min(first_day()))
                    .configure(|options| options.min = Some(first_day().to_string())),
                returns: DatePicker::new(lens!(Trip => returns)).on_update("change", |trip: &mut Trip, cx| {
                    trip.changes += 1;
                    cx.add("returns-shown");
                }),
                tags: Chips::new(lens!(Trip => tags))
                    .suggestions(|_: &Trip| vec!["beach".to_owned(), "mountain".to_owned(), "city".to_owned()])
                    .validator(Length::max(10)),
                colors: Chips::new(lens!(Trip => colors))
                    .suggestions(|_: &Trip| vec!["red".to_owned(), "green".to_owned()])
                    .only_suggestions()
                    .validator(|color: &String| {
                        if color == "green" {
                            Err(ValidationError::text("Green is sold out."))
                        } else {
                            Ok(())
                        }
                    }),
                book: Button::new(|_: &mut Trip, cx| cx.success("Booked.")),
            }),
        })
    }
}

fn app() -> App {
    let texts = Texts::builder()
        .add("en", "")
        .add("es", "")
        .widget_texts(&["en", "es"])
        .default_language("en")
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<TripPage>("/trip")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn trip() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<TripPage>(()).await;
    tester
}

/// The options of the widget whose wrapper is the element at `path`, as JSON.
fn options(tester: &Tester, path: &str) -> serde_json::Value {
    let element = tester.element(path).expect("the wrapper is there");
    serde_json::from_str(
        element
            .attribute("data-antilia-options")
            .expect("the wrapper has options"),
    )
    .unwrap()
}

/// The texts of the chips of the chips at `path`.
fn chip_texts(tester: &Tester, path: &str) -> Vec<String> {
    const TEXT: &str = r#"<span class="antilia-chip-text">"#;
    let element = tester.element(path).expect("the chips are there");
    let html = element.html();
    let field = &html[..html.find("<template>").expect("the chips have their template")];
    field
        .split(TEXT)
        .skip(1)
        .map(|chip| chip[..chip.find("</span>").expect("the text ends")].to_owned())
        .collect()
}

/// The version of the widget whose wrapper is the element at `path`.
fn version(tester: &Tester, path: &str) -> String {
    tester
        .element(path)
        .and_then(|element| element.attribute("data-bails-widget").map(str::to_owned))
        .expect("the wrapper has a version")
}

// The markup.

#[tokio::test]
async fn each_input_writes_its_wrapper_with_the_widget_around_the_control_the_form_sends() {
    let tester = trip().await;

    let country = tester.element("form:country").unwrap();
    assert_eq!(country.name(), "div", "the component's element is the wrapper");
    assert_eq!(country.attribute("class"), Some("antilia-dropdown"));
    assert_eq!(country.attribute("data-antilia-dropdown"), Some(""));
    assert_eq!(
        country.attribute("data-antilia"),
        None,
        "the server draws it, no widget script does"
    );
    let id = country
        .attribute("id")
        .expect("the wrapper has the component's id")
        .to_owned();
    tester
        .assert_contains(&format!(
            r#"id="{id}-control" name="country" aria-required="true" class="antilia-dropdown-native""#
        ))
        .assert_contains(
            r#"<option value="" selected></option><optgroup label="America"><option value="PA">Panamá</option><option value="CR">Costa Rica</option></optgroup><optgroup label="Europe"><option value="ES">España</option></optgroup></select><button type="button" class="antilia-dropdown-toggle""#,
        )
        .assert_contains(r#"<span class="antilia-dropdown-value antilia-dropdown-placeholder">Choose…</span>"#)
        .assert_contains(r#"<div class="antilia-dropdown-empty" hidden>No matches</div>"#)
        .assert_value("form:country", "")
        .assert_values("form:extras", &["Insurance"])
        .assert_value("form:leaves", "")
        .assert_value("form:tags", "beach");

    let extras = tester.element("form:extras").unwrap();
    assert_eq!(
        extras.attribute("class"),
        Some("antilia-dropdown antilia-dropdown-multiple")
    );
    assert_eq!(extras.attribute("data-more"), Some("+{0} more"));
    assert_eq!(extras.attribute("data-remove"), Some("Remove {0}"));
    tester.assert_contains(r#"multiple id="bails-form:extras-control" name="extras""#);

    let leaves = tester.element("form:leaves").unwrap();
    assert_eq!(leaves.attribute("class"), Some("antilia-datepicker"));
    assert_eq!(leaves.attribute("data-antilia"), Some("date-picker"));
    let leaves_options = options(&tester, "form:leaves");
    assert_eq!(leaves_options["locale"], "en");
    assert_eq!(leaves_options["time"], false);
    assert_eq!(leaves_options["min"], "2027-01-01");
    assert_eq!(leaves_options["open"], "Choose date");
    assert_eq!(leaves_options["previousMonth"], "Previous month");
    tester
        .assert_contains(
            r#"<input type="date" bails:id="leaves" id="bails-form:leaves-control" name="leaves" value="""#,
        )
        .assert_not_contains(r#"min="2027-01-01""#);
    let returns_options = options(&tester, "form:returns");
    assert_eq!(returns_options["time"], true);
    assert_eq!(returns_options["open"], "Choose date and time");

    let tags = tester.element("form:tags").unwrap();
    assert_eq!(
        tags.attribute("class"),
        Some("antilia-autocomplete antilia-autocomplete-multiple")
    );
    assert_eq!(tags.attribute("data-antilia"), None, "the server draws the chips");
    assert_eq!(tags.attribute("data-antilia-autocomplete"), Some(""));
    assert_eq!(tags.attribute("data-written"), Some(""));
    assert_eq!(tags.attribute("data-free"), Some(""));
    assert_eq!(tags.attribute("data-remove"), Some("Remove {0}"));
    assert_eq!(chip_texts(&tester, "form:tags"), ["beach"]);
    assert!(
        tags.html()
            .contains(r#"<ul data-suggestions=""><li>beach</li><li>mountain</li><li>city</li></ul></template>"#),
        "the suggestions are in the template: {}",
        tags.html()
    );
    let colors = tester.element("form:colors").unwrap();
    assert_eq!(colors.attribute("data-written"), Some(""));
    assert_eq!(colors.attribute("data-free"), None);
}

#[tokio::test]
async fn the_page_loads_the_script_and_the_style_sheets_of_each_input() {
    let tester = trip().await;

    let head = tester.head();
    let has = |kind: HeadKind, path: &str| head.iter().any(|item| item.kind == kind && item.url.contains(path));
    assert!(
        has(HeadKind::Script, "/widgets/date-picker-"),
        "the script of the date picker in {head:?}"
    );
    assert!(
        has(HeadKind::Style, "/widgets/date-picker-"),
        "the style sheet of the date picker in {head:?}"
    );
    assert!(
        has(HeadKind::Script, "/widgets/modules/dropdown-"),
        "the drop-down's module in {head:?}"
    );
    assert!(
        has(HeadKind::Style, "/widgets/dropdown-"),
        "the drop-down's style sheet in {head:?}"
    );
    assert!(
        has(HeadKind::Style, "/widgets/styles/no-script-"),
        "the style sheet without the client in {head:?}"
    );
    assert!(
        has(HeadKind::Script, "/widgets/modules/autocomplete-")
            && has(HeadKind::Style, "/widgets/styles/autocomplete-"),
        "the chips' module and style sheets, the auto-complete's, in {head:?}"
    );
    assert!(
        !has(HeadKind::Script, "/widgets/chips-"),
        "the browser draws no chips: {head:?}"
    );
}

#[tokio::test]
async fn the_texts_and_the_locale_are_those_of_the_pages_language() {
    let mut tester = Tester::new(app());
    tester.set_header(ACCEPT_LANGUAGE, "es-PA,es;q=0.9");
    tester.start::<TripPage>(()).await;

    tester.assert_contains(r#"<span class="antilia-dropdown-value antilia-dropdown-placeholder">Elija…</span>"#);
    assert_eq!(
        tester.element("form:extras").unwrap().attribute("data-more"),
        Some("+{0} más")
    );
    let leaves = options(&tester, "form:leaves");
    assert_eq!(leaves["locale"], "es");
    assert_eq!(leaves["open"], "Elegir fecha");
    assert_eq!(
        tester.element("form:tags").unwrap().attribute("data-remove"),
        Some("Quitar {0}")
    );
}

// Submitting.

#[tokio::test]
async fn a_valid_submit_writes_the_converted_values_into_the_state() {
    let mut tester = trip().await;

    tester
        .form("form")
        .select("country", "CR")
        .select_many("extras", &["Guide", "Insurance"])
        .fill("leaves", "2027-03-14")
        .fill("returns", "2027-03-21T18:30")
        .fill("tags", r#"["beach","Old town"]"#)
        .fill("colors", r#"["red"]"#)
        .submit_with("book")
        .await;

    tester
        .assert_feedback("messages", &["Booked."])
        .assert_text("country-shown", "Costa Rica")
        .assert_text("extras-shown", "Insurance, Guide")
        .assert_text("leaves-shown", "2027-03-14")
        .assert_text("returns-shown", "2027-03-21 18:30:00 (0 changes)")
        .assert_text("tags-shown", "beach, Old town")
        .assert_text("colors-shown", "red")
        .assert_value("form:country", "CR")
        .assert_values("form:extras", &["Insurance", "Guide"])
        .assert_value("form:leaves", "2027-03-14")
        .assert_value("form:returns", "2027-03-21T18:30")
        .assert_value("form:tags", "beach, Old town");
    assert_eq!(chip_texts(&tester, "form:tags"), ["beach", "Old town"]);
}

#[tokio::test]
async fn an_invalid_submit_shows_the_errors_on_the_fields_and_keeps_their_input() {
    let mut tester = trip().await;

    tester
        .form("form")
        .select("country", "")
        .fill("leaves", "2026-12-31")
        .fill("returns", "someday")
        .fill("tags", r#"["a very long tag"]"#)
        .fill("colors", r#"["blue"]"#)
        .submit_with("book")
        .await;

    tester
        .assert_feedback(
            "messages",
            &[
                "country is required.",
                "leaves must be at least 2027-01-01.",
                "returns must be a date and a time, such as 2026-12-31T14:30.",
                "tags must be at most 10 characters long.",
                "colors must be one of the choices.",
            ],
        )
        .assert_text("leaves-shown", "")
        .assert_text("tags-shown", "beach")
        .assert_value("form:leaves", "2026-12-31")
        .assert_value("form:returns", "someday")
        .assert_value("form:tags", "a very long tag");
    for field in ["leaves", "returns"] {
        tester.assert_contains(&format!(
            r#"aria-invalid="true" class="bails-invalid" bails:path="form:{field}">"#
        ));
    }
    for field in ["tags", "colors"] {
        tester.assert_contains(&format!(
            r#"class="antilia-autocomplete-native bails-invalid" aria-invalid="true" bails:path="form:{field}">"#
        ));
    }
    tester
        .assert_contains(
            r#"class="antilia-dropdown-native bails-invalid" aria-invalid="true" bails:path="form:country">"#,
        )
        .assert_contains(
            r#"aria-controls="bails-form:country-control-list" aria-required="true" aria-invalid="true">"#,
        );
    tester.assert_not_contains(r#"class="bails-invalid" bails:path="form:extras""#);

    tester
        .form("form")
        .select("country", "PA")
        .fill("leaves", "2027-01-01")
        .fill("returns", "")
        .fill("tags", "")
        .fill("colors", r#"["red","green"]"#)
        .submit_with("book")
        .await;
    tester
        .assert_feedback("messages", &["Green is sold out."])
        .assert_text("country-shown", "")
        .assert_value("form:colors", "red, green");
}

#[tokio::test]
async fn a_choice_or_a_value_the_widget_would_not_send_is_refused() {
    let mut tester = trip().await;

    tester
        .form("form")
        .fill("leaves", "2027-02-01")
        .fill("tags", "[1")
        .submit_with("book")
        .await;

    tester.assert_feedback(
        "messages",
        &["country is required.", "tags must be one of the choices."],
    );
}

#[tokio::test]
async fn the_form_works_without_the_client_with_the_values_of_chips_apart_by_commas() {
    let mut tester = trip().await;
    tester.set_javascript(false);

    tester
        .form("form")
        .select("country", "ES")
        .fill("leaves", "2027-05-01")
        .fill("tags", " city,  beach ,")
        .submit_with("book")
        .await;

    tester
        .assert_feedback("messages", &["Booked."])
        .assert_text("country-shown", "España")
        .assert_text("leaves-shown", "2027-05-01")
        .assert_text("tags-shown", "city, beach")
        .assert_value("form:tags", "city, beach");
}

// Ajax.

#[tokio::test]
async fn a_change_by_ajax_writes_the_converted_value_before_the_handler_and_keeps_the_widget() {
    let mut tester = trip().await;
    let before = version(&tester, "form:returns");

    tester
        .fire_with("form:returns", "change", &[("returns", "2027-04-02T09:15")])
        .await;
    tester
        .assert_updated("returns-shown")
        .assert_text("returns-shown", "2027-04-02 09:15:00 (1 changes)");
    assert!(
        tester.element("form:returns").is_some(),
        "the change's answer leaves the picker alone"
    );
    assert_eq!(version(&tester, "form:returns"), before);
}
