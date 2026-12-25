//! A field made of other fields, with one value (#948), as Wicket's `FormComponentPanel`: a date of a day, a month and a
//! year, and an amount that holds such a date.

use bails::form::{FeedbackPanel, Range, ValidationError};
use bails::{
    App, Button, Component, ComponentExt, DropDownChoice, FieldPanel, Form, Handle, Label, Mode, Page, PageContext,
    Place, Result, TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const STAY_FROM: Handle = Handle::new();
const SUMMARY: Handle = Handle::new();

#[template("templates/stay.html")]
struct StayView;

#[template("templates/stay_day.html")]
struct DayView;

#[template("templates/stay_price.html")]
struct PriceView;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Day(u8, u8, u16);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Price {
    number: u32,
    currency: String,
    until: Option<Day>,
}

#[derive(Default, Serialize, Deserialize)]
struct Stay {
    from: Option<Day>,
    price: Price,
    born: Option<Day>,
    saved: u32,
}

/// What the fields of a day write into.
#[derive(Clone, Default)]
struct DayParts {
    day: Option<u8>,
    month: Option<u8>,
    year: Option<u16>,
}

fn day<S, L>(lens: L) -> FieldPanel<L, Option<Day>, DayParts, impl Component<DayParts>>
where
    L: bails::Binding<S, Place, Value = Option<Day>>,
{
    FieldPanel::new(
        lens,
        DayView {
            day: TextField::new(lens!(DayParts => day)).validator(Range::between(1, 31)),
            month: DropDownChoice::new(lens!(DayParts => month), |_: &DayParts| vec![None, Some(1), Some(2)]).renderer(
                (
                    |month: &Option<u8>| month.map(|month| month.to_string()).unwrap_or_default(),
                    |month: &Option<u8>| format!("{month:?}"),
                ),
            ),
            year: TextField::new(lens!(DayParts => year)),
        },
        |day: &Option<Day>| DayParts {
            day: day.map(|day| day.0),
            month: day.map(|day| day.1),
            year: day.map(|day| day.2),
        },
        |parts: DayParts| match (parts.day, parts.month, parts.year) {
            (None, None, None) => Ok(None),
            (Some(30 | 31), Some(2), Some(_)) | (None, ..) | (_, None, _) | (.., None) => {
                Err(ValidationError::text("no such day"))
            }
            (Some(day), Some(month), Some(year)) => Ok(Some(Day(day, month, year))),
        },
    )
}

struct StayPage;

impl Page for StayPage {
    type Params = ();
    type State = Stay;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Stay> {
        Ok(Stay {
            price: Price {
                number: 10,
                currency: "PAB".to_owned(),
                until: Some(Day(7, 2, 2027)),
            },
            ..Stay::default()
        })
    }

    fn build(_stay: &Stay) -> Box<dyn Component<Stay>> {
        Box::new(StayView {
            messages: FeedbackPanel::new(),
            summary: Label::new(|stay: &Stay| {
                format!("{:?} {:?} {:?} {}", stay.from, stay.price, stay.born, stay.saved)
            })
            .handle(SUMMARY),
            stay: Form::new(stay_view::Stay {
                from: day(lens!(Stay => from))
                    .required()
                    .validator(|day: &Option<Day>| match day {
                        Some(Day(.., year)) if *year < 2000 => Err(ValidationError::text("too long ago")),
                        _ => Ok(()),
                    })
                    .on_update("change", |_: &mut Stay, cx| cx.add(&SUMMARY))
                    .on_update_error(|_: &mut Stay, cx| cx.add(&STAY_FROM))
                    .handle(STAY_FROM),
                from_messages: FeedbackPanel::within("from"),
                price: FieldPanel::new(
                    lens!(Stay => price),
                    PriceView {
                        number: TextField::new(lens!(Price => number)),
                        currency: TextField::new(lens!(Price => currency))
                            .on_update("change", |price: &mut Price, _| price.currency.make_ascii_uppercase()),
                        until: day(lens!(Price => until)),
                    },
                    Price::clone,
                    Ok,
                ),
                guest: Form::new(stay_view::stay::Guest {
                    born: day(lens!(Stay => born)),
                }),
                save: Button::new(|stay: &mut Stay, _| stay.saved += 1),
            }),
        })
    }
}

async fn started() -> Tester {
    let mut tester = Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<StayPage>("/stay")
            .build(),
    );
    tester.start::<StayPage>(()).await;
    tester
}

const PRICE: &str = "Price { number: 10, currency: \"PAB\", until: Some(Day(7, 2, 2027)) }";

#[tokio::test]
async fn the_fields_inside_show_the_parts_of_the_value() {
    let tester = started().await;
    tester
        .assert_attribute("stay:from", "role", "group")
        .assert_attribute("stay:from:day", "name", "from:day")
        .assert_value("stay:from:day", "")
        .assert_value("stay:price:number", "10")
        .assert_value("stay:price:until:day", "7")
        .assert_value("stay:price:until:month", "2")
        .assert_attribute("stay:guest:born:day", "name", "guest:born:day")
        // A change of any field inside brings them all.
        .assert_attribute("stay:from", "data-bails-ajax", r#"{"change":{"f":true}}"#)
        .assert_contains("for=\"bails-stay:from:day\"");
}

#[tokio::test]
async fn a_submit_joins_the_parts_with_and_without_javascript() {
    for javascript in [true, false] {
        let mut tester = started().await;
        tester.set_javascript(javascript);
        tester
            .form("stay")
            .fill("from:day", "3")
            .select("from:month", "1")
            .fill("from:year", "2026")
            .fill("price:number", "25")
            .fill("price:until:day", "8")
            .fill("guest:born:day", "1")
            .select("guest:born:month", "1")
            .fill("guest:born:year", "1990")
            .submit_with("save")
            .await;
        tester.assert_feedback("messages", &[]).assert_text(
            "summary",
            "Some(Day(3, 1, 2026)) Price { number: 25, currency: \"PAB\", until: Some(Day(8, 2, 2027)) } \
             Some(Day(1, 1, 1990)) 1",
        );
    }
}

#[tokio::test]
async fn a_refused_panel_marks_the_fields_inside_and_they_keep_their_input() {
    // Nothing typed into a required one.
    let mut tester = started().await;
    tester
        .form("stay")
        .fill("price:until:day", "")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["from is required.", "no such day"])
        .assert_feedback("stay:from_messages", &["from is required."])
        .assert_attribute("stay:from", "aria-invalid", "true")
        .assert_attribute("stay:from:day", "aria-invalid", "true")
        .assert_attribute("stay:from:month", "class", "bails-invalid")
        .assert_attribute("stay:price", "aria-invalid", "true")
        .assert_attribute("stay:price:until:year", "aria-invalid", "true")
        .assert_no_attribute("stay:price:number", "aria-invalid")
        .assert_no_attribute("stay:guest:born", "aria-invalid")
        .assert_value("stay:price:until:day", "")
        .assert_value("stay:price:until:year", "2027")
        .assert_text("summary", &format!("None {PRICE} None 0"));

    // What the join refuses, and what the validator does.
    for (day, month, year, message) in [("30", "2", "2026", "no such day"), ("3", "2", "1999", "too long ago")] {
        tester
            .form("stay")
            .fill("from:day", day)
            .select("from:month", month)
            .fill("from:year", year)
            .fill("price:until:day", "7")
            .submit_with("save")
            .await;
        tester
            .assert_feedback("messages", &[message])
            .assert_value("stay:from:day", day)
            .assert_value("stay:from:month", month)
            .assert_value("stay:from:year", year)
            .assert_attribute("stay:from:year", "aria-invalid", "true");
    }
}

#[tokio::test]
async fn a_field_inside_that_refuses_its_input_is_marked_alone_and_the_panel_joins_nothing() {
    let mut tester = started().await;
    tester
        .form("stay")
        .fill("from:day", "32")
        .fill("from:year", "x")
        .submit_with("save")
        .await;
    tester
        .assert_feedback(
            "messages",
            &["day must be between 1 and 31.", "year must be a whole number."],
        )
        .assert_attribute("stay:from", "aria-invalid", "true")
        .assert_attribute("stay:from:day", "aria-invalid", "true")
        .assert_no_attribute("stay:from:month", "aria-invalid")
        .assert_value("stay:from:day", "32")
        .assert_value("stay:from:year", "x")
        .assert_text("summary", &format!("None {PRICE} None 0"));
}

#[tokio::test]
async fn an_ajax_behavior_of_the_panel_takes_the_whole_value() {
    let mut tester = started().await;
    let fields = |day| {
        [
            ("from:day", day),
            ("from:month", "2"),
            ("from:year", "2026"),
            ("price:number", "99"),
        ]
    };
    tester.fire_with("stay:from", "change", &fields("4")).await;
    tester
        .assert_updated("summary")
        .assert_text("summary", &format!("Some(Day(4, 2, 2026)) {PRICE} None 0"));

    tester.fire_with("stay:from", "change", &fields("31")).await;
    tester
        .assert_updated("stay:from")
        .assert_value("stay:from:day", "31")
        .assert_attribute("stay:from:day", "aria-invalid", "true")
        .assert_text("summary", &format!("Some(Day(4, 2, 2026)) {PRICE} None 0"));
}

#[tokio::test]
async fn an_event_of_a_component_inside_has_the_parts_as_its_state() {
    let mut tester = started().await;
    tester
        .fire_with("stay:price:currency", "change", &[("price:currency", "eur")])
        .await;
    tester.reload().await;
    tester.assert_value("stay:price:currency", "EUR");
}
