//! The bounds of the validators of the date and time pickers in what they offer (#1521).

use antilia_widgets::{DatePicker, TimeField, WidgetTextsExt, WidgetsExt, ZonedDatePicker};
use bails::form::{Awaiting, Range, StepRange, ValidationError};
use bails::{App, Button, Component, FeedbackPanel, Form, Mode, Page, PageContext, Result, Texts, lens, template};
use bails_test::Tester;
use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};

#[template("templates/picker_bounds.html")]
struct BoundsView;

#[derive(Default, Serialize, Deserialize)]
struct Bounded {
    day: Option<NaiveDate>,
    date: NaiveDate,
    moment: Option<NaiveDateTime>,
    instant: Option<DateTime<Utc>>,
    time: Option<NaiveTime>,
}

fn day(text: &str) -> NaiveDate {
    text.parse().expect("a day")
}

fn time(text: &str) -> NaiveTime {
    text.parse().expect("a time")
}

fn utc(text: &str) -> DateTime<Utc> {
    text.parse().expect("a moment")
}

fn zone(_: &Bounded) -> FixedOffset {
    FixedOffset::east_opt(3600).expect("an offset")
}

struct BoundsPage;

impl Page for BoundsPage {
    type Params = ();
    type State = Bounded;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Bounded> {
        Ok(Bounded {
            date: day("2027-01-15"),
            ..Bounded::default()
        })
    }

    fn build(_state: &Bounded) -> Box<dyn Component<Bounded>> {
        let january = || Range::between(day("2027-01-10"), day("2027-01-20"));
        Box::new(BoundsView {
            messages: FeedbackPanel::new(),
            form: Form::new(bounds_view::Form {
                day: DatePicker::new(lens!(Bounded => day)).validator(january()),
                narrower: DatePicker::new(lens!(Bounded => date))
                    .validator(january())
                    .validator(Range::min(day("2027-01-11")))
                    .min("2027-01-12")
                    .configure(|options| options.max = Some("2027-01-18".into())),
                wider: DatePicker::new(lens!(Bounded => date))
                    .validator(january())
                    .min("2027-01-01")
                    .max("2027-12-31"),
                far: DatePicker::new(lens!(Bounded => day)).validator(Range::between(NaiveDate::MIN, NaiveDate::MAX)),
                moment: DatePicker::new(lens!(Bounded => moment))
                    .validator(Range::min(day("2027-01-10").and_time(time("09:30:15.250")))),
                zoned: ZonedDatePicker::new(lens!(Bounded => instant), zone)
                    .validator(Range::between(utc("2027-01-10T08:00:00Z"), utc("2027-01-30T08:00:00Z")))
                    .validator(Awaiting::new(|instant: &Option<DateTime<Utc>>, _: &PageContext<'_>| {
                        let booked = instant.filter(|instant| *instant == utc("2027-01-15T08:00:00Z"));
                        async move {
                            tokio::task::yield_now().await;
                            booked.map_or(Ok(()), |at| {
                                let next = ValidationError::new("next-free").with("at", at + TimeDelta::hours(5));
                                Err(ValidationError::new("booked").with("at", at).and(next))
                            })
                        }
                    }))
                    .max(utc("2027-01-20T08:00:00Z")),
                zoned_far: ZonedDatePicker::new(lens!(Bounded => instant), zone)
                    .validator(Range::between(DateTime::<Utc>::MIN_UTC, DateTime::<Utc>::MAX_UTC)),
                stepped: TimeField::new(lens!(Bounded => time))
                    .validator(Range::between(time("07:00"), time("20:00")).step(900)),
                given: TimeField::new(lens!(Bounded => time))
                    .minute_step(5)
                    .min("08:10")
                    .validator(Range::min(time("07:00")).step(900)),
                uneven: TimeField::new(lens!(Bounded => time)).validator(StepRange::new(45 * 60)),
                seconds: TimeField::new(lens!(Bounded => time)).validator(Range::min(time("07:00:30"))),
                save: Button::new(|_: &mut Bounded, cx| cx.success("Saved.")),
            }),
        })
    }
}

async fn page() -> Tester {
    let texts = Texts::builder()
        .add(
            "en",
            "out-of-range = { $label } must be between { $min } and { $max }.\n\
             booked = { $at } is booked.\n\
             next-free = { $at } is free.",
        )
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<BoundsPage>("/bounds")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<BoundsPage>(()).await;
    tester
}

/// The tag of the `<input>` of the picker `name`, and the tag of its wrapper.
fn tags(tester: &Tester, name: &str) -> (String, String) {
    let html = tester
        .element(&format!("form:{name}"))
        .expect("the picker is there")
        .html()
        .to_owned();
    let mut tags = html.split_inclusive('>').map(str::to_owned);
    let wrapper = tags.next().expect("the wrapper");
    (tags.next().expect("the input"), wrapper)
}

#[track_caller]
fn assert_bounds(tester: &Tester, name: &str, min: Option<&str>, max: Option<&str>) {
    let (input, wrapper) = tags(tester, name);
    let dates = wrapper.contains("data-antilia-datepicker");
    for (bound, value) in [("min", min), ("max", max)] {
        for (tag, attribute) in [
            (&input, format!(" {bound}=\"")),
            (&wrapper, format!(" data-{bound}=\"")),
        ] {
            if attribute.contains("data-") && !dates {
                continue;
            }
            match value {
                Some(value) => assert!(
                    tag.contains(&format!("{attribute}{value}\"")),
                    "{bound} {value} in {tag}"
                ),
                None => assert!(!tag.contains(&attribute), "no {bound} in {tag}"),
            }
        }
    }
}

#[tokio::test]
async fn the_date_pickers_offer_what_their_validators_take() {
    let tester = page().await;
    assert_bounds(&tester, "day", Some("2027-01-10"), Some("2027-01-20"));
    assert_bounds(&tester, "narrower", Some("2027-01-12"), Some("2027-01-18"));
    assert_bounds(&tester, "wider", Some("2027-01-10"), Some("2027-01-20"));
    assert_bounds(&tester, "zoned", Some("2027-01-10T09:00"), Some("2027-01-20T09:00"));
    assert!(!tags(&tester, "zoned").0.contains(" step="));
}

#[tokio::test]
async fn a_bound_a_picker_cannot_show_is_left_to_the_server() {
    let tester = page().await;
    assert_bounds(&tester, "far", None, None);
    assert_bounds(&tester, "zoned-far", None, None);
}

#[tokio::test]
async fn a_first_time_with_seconds_lets_the_browser_take_whole_minutes() {
    let tester = page().await;
    assert_bounds(&tester, "moment", Some("2027-01-10T09:30:15"), None);
    assert!(tags(&tester, "moment").0.contains(r#" step="any""#));
    assert_bounds(&tester, "seconds", Some("07:00:30"), None);
    assert!(tags(&tester, "seconds").0.contains(r#" step="any""#));
}

#[tokio::test]
async fn a_time_field_steps_as_its_validator_does() {
    let tester = page().await;
    let clock = |name: &str| {
        let html = tester
            .element(&format!("form:{name}"))
            .expect("the field")
            .html()
            .to_owned();
        let (_, after) = html.split_once(r#"min="0" max="59" step=""#).expect("the minutes");
        after.split('"').next().unwrap_or_default().to_owned()
    };
    assert_bounds(&tester, "stepped", Some("07:00"), Some("20:00"));
    assert!(tags(&tester, "stepped").0.contains(r#" step="900""#));
    assert_eq!(clock("stepped"), "15");

    assert_bounds(&tester, "given", Some("08:10"), None);
    assert_eq!(clock("given"), "5");

    // 00:45 and 01:30: no step of the minutes of every hour.
    assert_eq!(clock("uneven"), "1");
    assert!(tags(&tester, "uneven").0.contains(r#" step="60""#));
}

#[tokio::test]
async fn the_validator_still_refuses_with_its_own_message() {
    let mut tester = page().await;
    tester.form("form").fill("day", "2027-01-09").submit_with("save").await;
    let html = tester.html();
    assert!(html.contains("day must be between"), "{html}");
}

#[tokio::test]
async fn a_range_of_moments_refuses_on_the_clock_of_the_picker_s_zone() {
    let mut tester = page().await;
    tester
        .form("form")
        .fill("zoned", "2027-01-10T08:59")
        .submit_with("save")
        .await;
    let html = tester.html();
    let message = "must be between 1/10/2027, 9:00\u{202f}AM and 1/30/2027, 9:00\u{202f}AM.";
    assert!(html.contains(message), "no {message:?} in {html}");

    tester
        .form("form")
        .fill("zoned", "2027-01-10T09:00")
        .submit_with("save")
        .await;
    assert!(!tester.html().contains("must be between"), "{}", tester.html());
}

#[tokio::test]
async fn a_validator_that_awaits_refuses_on_the_clock_of_the_picker_s_zone() {
    let mut tester = page().await;
    tester
        .form("form")
        .fill("zoned", "2027-01-15T09:00")
        .submit_with("save")
        .await;
    let html = tester.html();
    for message in [
        "1/15/2027, 9:00\u{202f}AM is booked.",
        "1/15/2027, 2:00\u{202f}PM is free.",
    ] {
        assert!(html.contains(message), "no {message:?} in {html}");
    }

    tester
        .form("form")
        .fill("zoned", "2027-01-15T10:00")
        .submit_with("save")
        .await;
    assert!(!tester.html().contains("is booked"), "{}", tester.html());
}
