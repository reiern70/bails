//! The groups of inputs placed freely in the markup (#946): radio buttons and check boxes in the rows of a table, beside
//! other fields, as Wicket's `RadioGroup` and `CheckGroup`.

use bails::form::FeedbackPanel;
use bails::{
    App, Button, Check, CheckGroup, CheckGroupSelector, Component, ComponentExt, Form, Handle, Label, ListView, Mode,
    Page, PageContext, Radio, RadioGroup, Result, TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const SUMMARY: Handle = Handle::new();

#[template("templates/groups.html")]
struct TripView;

#[derive(Default, Serialize, Deserialize)]
struct Trip {
    cabin: String,
    flight: Option<u32>,
    extras: Vec<u32>,
    note: String,
    /// The rows that cannot be chosen, and those not shown.
    full: Vec<u32>,
    hidden: Vec<u32>,
    saved: u32,
}

/// The state a test starts from, as JSON.
#[derive(Clone, Serialize, Deserialize)]
struct Start {
    trip: String,
}

struct TripPage;

impl Page for TripPage {
    type Params = Start;
    type State = Trip;

    async fn init(start: Start, _cx: &PageContext<'_>) -> Result<Trip> {
        Ok(serde_json::from_str(&start.trip).expect("a trip"))
    }

    fn build(_trip: &Trip) -> Box<dyn Component<Trip>> {
        Box::new(TripView {
            messages: FeedbackPanel::new(),
            summary: Label::new(|trip: &Trip| {
                format!(
                    "{} {:?} {:?} {} {}",
                    trip.cabin, trip.flight, trip.extras, trip.note, trip.saved
                )
            })
            .handle(SUMMARY),
            trip: Form::new(trip_view::Trip {
                cabin: RadioGroup::new(
                    lens!(Trip => cabin),
                    trip_view::trip::Cabin {
                        eco: Radio::new("eco".to_owned()),
                        first: Radio::new("first".to_owned()),
                    },
                ),
                flight: RadioGroup::new(
                    lens!(Trip => flight),
                    trip_view::trip::Flight {
                        rows: ListView::new(
                            |_: &Trip| vec![11_u32, 12, 13],
                            |number: u32| trip_view::trip::flight::Rows {
                                pick: Radio::new(Some(number))
                                    .enabled_when(move |trip: &Trip| !trip.full.contains(&number)),
                                note: TextField::new(lens!(Trip => note)).visible_when(move |_: &Trip| number == 11),
                            },
                        ),
                    },
                )
                .required()
                .on_update("change", |_: &mut Trip, cx| cx.add(&SUMMARY)),
                all: CheckGroupSelector::of("extras"),
                extras: CheckGroup::new(
                    lens!(Trip => extras),
                    trip_view::trip::Extras {
                        every: CheckGroupSelector::new().enabled_when(|trip: &Trip| trip.saved == 0),
                        rows: ListView::new(
                            |_: &Trip| vec![1_u32, 2, 3],
                            |number: u32| trip_view::trip::extras::Rows {
                                pick: Check::new(number)
                                    .enabled_when(move |trip: &Trip| !trip.full.contains(&number))
                                    .visible_when(move |trip: &Trip| !trip.hidden.contains(&number)),
                            },
                        ),
                    },
                )
                .on_update("change", |_: &mut Trip, cx| cx.add(&SUMMARY)),
                save: Button::new(|trip: &mut Trip, _| trip.saved += 1),
            }),
        })
    }
}

async fn started(trip: Trip) -> Tester {
    let mut tester = Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<TripPage>("/trip")
            .build(),
    );
    let trip = serde_json::to_string(&trip).expect("it is JSON");
    tester.start::<TripPage>(Start { trip }).await;
    tester
}

#[tokio::test]
async fn an_input_is_named_after_its_group_and_sends_its_path_from_it() {
    let tester = started(Trip {
        flight: Some(12),
        extras: vec![3],
        ..Trip::default()
    })
    .await;

    tester
        .assert_attribute("trip:cabin", "role", "radiogroup")
        .assert_no_attribute("trip:cabin", "aria-required")
        .assert_no_attribute("trip:flight", "role")
        .assert_attribute("trip:cabin:eco", "name", "cabin")
        .assert_attribute("trip:cabin:eco", "value", "eco")
        .assert_attribute("trip:flight:rows:12:pick", "name", "flight")
        .assert_attribute("trip:flight:rows:12:pick", "value", "rows:12:pick")
        .assert_attribute("trip:flight:rows:12:pick", "checked", "")
        .assert_no_attribute("trip:flight:rows:11:pick", "checked")
        .assert_attribute("trip:flight:rows:11:note", "name", "flight:rows:11:note")
        .assert_attribute("trip:extras:rows:3:pick", "checked", "")
        .assert_no_attribute("trip:extras:rows:1:pick", "checked");
}

#[tokio::test]
async fn a_submit_writes_the_values_of_the_chosen_inputs_with_and_without_javascript() {
    for javascript in [true, false] {
        let mut tester = started(Trip::default()).await;
        tester.set_javascript(javascript);
        tester
            .form("trip")
            .select("cabin", "first")
            .check("flight:rows:11:pick", true)
            .check("flight:rows:13:pick", true)
            .fill("flight:rows:11:note", "window")
            .check("extras:rows:3:pick", true)
            .check("extras:rows:1:pick", true)
            .submit_with("save")
            .await;
        tester.assert_text("summary", "first Some(13) [1, 3] window 1");

        tester.form("trip").select_many("extras", &[]).submit_with("save").await;
        tester.assert_text("summary", "first Some(13) [] window 2");
    }
}

#[tokio::test]
async fn a_refused_form_keeps_the_inputs_chosen_and_marks_the_group() {
    let mut tester = started(Trip {
        extras: vec![2],
        ..Trip::default()
    })
    .await;

    tester
        .form("trip")
        .select("cabin", "eco")
        .select_many("extras", &["rows:1:pick"])
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["flight is required."])
        .assert_attribute("trip:flight", "aria-invalid", "true")
        .assert_attribute("trip:flight", "class", "bails-invalid")
        .assert_no_attribute("trip:extras", "aria-invalid")
        .assert_attribute("trip:cabin:eco", "checked", "")
        .assert_attribute("trip:extras:rows:1:pick", "checked", "")
        .assert_no_attribute("trip:extras:rows:2:pick", "checked")
        .assert_text("summary", "None [2] 0");
}

#[tokio::test]
async fn an_input_the_page_does_not_offer_is_refused() {
    for (flight, extras) in [
        ("rows:12:pick", "rows:1:pick"), // Disabled, and hidden.
        ("rows:14:pick", "rows:4:pick"), // No such rows.
        ("rows:11:note", "rows"),        // No inputs of the group.
        ("13", "3"),                     // Values.
        ("", "a b::"),
    ] {
        let mut tester = started(Trip {
            full: vec![12],
            hidden: vec![1],
            ..Trip::default()
        })
        .await;
        tester
            .fire_with(
                "trip",
                "submit",
                &[
                    ("flight", flight),
                    ("extras", "rows:2:pick"),
                    ("extras", extras),
                    ("save", ""),
                ],
            )
            .await;
        tester
            .assert_feedback(
                "messages",
                &[
                    "flight must be one of the choices.",
                    "extras must be one of the choices.",
                ],
            )
            .assert_text("summary", "None [] 0");
    }
}

#[tokio::test]
async fn a_disabled_input_stays_as_the_state_has_it_and_a_value_no_input_shows_goes() {
    let mut tester = started(Trip {
        flight: Some(12),
        extras: vec![1, 2, 9],
        full: vec![12, 2, 3],
        hidden: vec![1],
        ..Trip::default()
    })
    .await;
    tester
        .assert_attribute("trip:flight:rows:12:pick", "disabled", "")
        .assert_attribute("trip:extras:rows:2:pick", "checked", "");

    tester.form("trip").submit_with("save").await;

    tester.assert_text("summary", "Some(12) [2] 1");
}

#[tokio::test]
async fn an_ajax_behavior_of_a_group_takes_its_value_from_its_own_inputs_alone() {
    let mut tester = started(Trip::default()).await;
    tester.assert_contains("input[type=\\&quot;checkbox\\&quot;][name=\\&quot;extras\\&quot;]");

    tester
        .fire_with(
            "trip:extras",
            "change",
            &[("extras", "rows:3:pick"), ("extras", "rows:2:pick")],
        )
        .await;
    tester.assert_updated("summary").assert_text("summary", "None [2, 3] 0");

    tester
        .fire_with("trip:flight", "change", &[("flight", "rows:11:pick")])
        .await;
    tester.assert_text("summary", "Some(11) [2, 3] 0");

    tester
        .fire_with("trip:flight", "change", &[("flight", "rows:99:pick")])
        .await;
    tester.assert_text("summary", "Some(11) [2, 3] 0");

    tester.fire_with("trip:extras", "change", &[]).await;
    tester.assert_text("summary", "Some(11) [] 0");
}

#[tokio::test]
async fn a_selector_names_its_group_sends_nothing_and_is_disabled_until_the_client_enables_it() {
    let mut tester = started(Trip::default()).await;
    tester
        .assert_attribute("trip:extras", "data-bails-check-group", "trip:extras")
        .assert_attribute("trip:extras", "data-bails-check-name", "extras")
        .assert_no_attribute("trip:flight", "data-bails-check-group")
        .assert_no_attribute("trip:all", "name")
        .assert_no_attribute("trip:all", "checked");
    for selector in ["trip:all", "trip:extras:every"] {
        tester
            .assert_attribute(selector, "data-bails-selects", "trip:extras")
            .assert_attribute(selector, "disabled", "");
    }

    tester
        .form("trip")
        .select("flight", "rows:11:pick")
        .select_many("extras", &["rows:1:pick"])
        .submit_with("save")
        .await;

    // One the application disabled is never enabled.
    tester
        .assert_text("summary", "Some(11) [1] 1")
        .assert_attribute("trip:extras:every", "disabled", "")
        .assert_no_attribute("trip:extras:every", "data-bails-selects");
}
