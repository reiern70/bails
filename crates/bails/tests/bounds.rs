//! The bounds and the step of a field's validators in its element (#1159).

use bails::form::{Converter, FeedbackPanel, Range, StepRange, ValidationError};
use bails::{App, Button, Component, Form, Mode, Page, PageContext, RenderContext, Result, TextField, lens, template};
use bails_test::Tester;
use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[template("templates/bounds.html")]
struct BookingView;

#[derive(Default, Serialize, Deserialize)]
struct Booking {
    people: Option<u32>,
    rooms: Option<u32>,
    boxes: i64,
    #[serde(with = "rust_decimal::serde::str_option")]
    price: Option<Decimal>,
    tip: Option<f64>,
    day: Option<NaiveDate>,
    hour: Option<NaiveTime>,
    start: Option<NaiveDateTime>,
    age: Option<u32>,
    #[serde(with = "rust_decimal::serde::str_option")]
    rate: Option<Decimal>,
    cents: u32,
}

/// Cents shown as whole euros.
struct Euros;

impl Converter<u32> for Euros {
    fn read(&self, input: &str, _cx: &PageContext<'_>) -> std::result::Result<u32, ValidationError> {
        let euros: u32 = input.parse().map_err(|_| ValidationError::new("not-an-integer"))?;
        Ok(euros * 100)
    }

    fn write(&self, cents: &u32, _cx: &RenderContext<'_>) -> String {
        (cents / 100).to_string()
    }
}

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn time(hour: u32, minute: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(hour, minute, 0).unwrap()
}

struct BookingPage;

impl Page for BookingPage {
    type Params = ();
    type State = Booking;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Booking> {
        Ok(Booking {
            boxes: 12,
            price: Some(Decimal::new(1250, 2)),
            ..Booking::default()
        })
    }

    fn build(_booking: &Booking) -> Box<dyn Component<Booking>> {
        Box::new(BookingView {
            messages: FeedbackPanel::new(),
            form: Form::new(booking_view::Form {
                people: TextField::new(lens!(Booking => people))
                    .validator(Range::between(1, 99))
                    .validator(Range::max(40)),
                rooms: TextField::new(lens!(Booking => rooms)).validator(Range::between(1, 9)),
                boxes: TextField::new(lens!(Booking => boxes)).validator(Range::between(6, 60).step(6)),
                price: TextField::new(lens!(Booking => price)).validator(Range::min(Decimal::ONE)),
                tip: TextField::new(lens!(Booking => tip)).validator(StepRange::new(0.05)),
                day: TextField::new(lens!(Booking => day)).validator(Range::min(day("2026-01-05")).step(7)),
                hour: TextField::new(lens!(Booking => hour))
                    .validator(Range::between(time(8, 0), time(18, 30)).step(15 * 60)),
                start: TextField::new(lens!(Booking => start))
                    .validator(Range::max(day("2026-12-31").and_time(time(12, 0)))),
                age: TextField::new(lens!(Booking => age)).validator(Range::min(18)),
                rate: TextField::new(lens!(Booking => rate))
                    .localized()
                    .validator(Range::max(Decimal::TEN)),
                cents: TextField::new(lens!(Booking => cents))
                    .converter(Euros)
                    .validator(Range::between(100, 900).step(100)),
                save: Button::new(|_: &mut Booking, _| {}),
            }),
        })
    }
}

async fn tester() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<BookingPage>("/booking")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<BookingPage>(()).await;
    tester
}

#[tokio::test]
async fn the_element_gets_the_bounds_its_type_has() {
    let tester = tester().await;

    for (field, min, max, step) in [
        ("people", Some("1"), Some("40"), None),
        // The template's stricter bound stays, and its laxer one goes.
        ("rooms", Some("3"), Some("9"), None),
        ("boxes", Some("6"), Some("60"), Some("6")),
        // The browser would count whole numbers from the `min`, and refuse 12.50.
        ("price", Some("1"), None, Some("any")),
        ("tip", None, None, Some("0.05")),
        ("day", Some("2026-01-05"), None, Some("7")),
        ("hour", Some("08:00"), Some("18:30"), Some("900")),
        ("start", None, Some("2026-12-31T12:00"), None),
        ("age", None, None, None),
        ("rate", None, None, None),
        // In the converter's unit, which the step may not be in.
        ("cents", Some("1"), Some("9"), Some("any")),
    ] {
        let element = tester.element(&format!("form:{field}")).unwrap();
        assert_eq!(element.attribute("min"), min, "{field}");
        assert_eq!(element.attribute("max"), max, "{field}");
        assert_eq!(element.attribute("step"), step, "{field}");
    }
}

#[tokio::test]
async fn the_server_checks_the_steps() {
    let mut tester = tester().await;
    let good = [
        ("boxes", "12"),
        ("cents", "2"),
        ("tip", "0.15"),
        ("day", "2026-01-19"),
        ("hour", "08:45"),
        ("save", ""),
    ];
    tester.fire_with("form", "submit", &good).await;
    tester
        .assert_status(http::StatusCode::OK)
        .assert_feedback("messages", &[]);

    for (field, value, message) in [
        ("boxes", "13", "boxes must go in steps of 6 from 6."),
        ("boxes", "66", "boxes must be between 6 and 60."),
        ("tip", "0.16", "tip must go in steps of 0.05 from 0."),
        ("hour", "08:50", "hour must go in steps of 00:15 from 08:00."),
    ] {
        let sent: Vec<(&str, &str)> = good
            .iter()
            .map(|(name, kept)| (*name, if *name == field { value } else { *kept }))
            .collect();
        tester.fire_with("form", "submit", &sent).await;
        tester
            .assert_status(http::StatusCode::OK)
            .assert_feedback("messages", &[message]);
    }

    tester
        .fire_with(
            "form",
            "submit",
            &[("boxes", "12"), ("cents", "2"), ("day", "2026-01-20")],
        )
        .await;
    tester.assert_contains("day must go in steps of 7 from ");
}
