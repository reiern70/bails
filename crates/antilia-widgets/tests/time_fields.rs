//! The time field (#370), of a time of day alone, and the zoned date picker (#371), of a moment picked on the clock of
//! a time zone: the markup the server writes, the clock of the language's region, the server's strict reading, the first
//! and last times and moments, refused and never moved, the times a zone's clocks skip or go through twice, and the form
//! sent without the client.

use antilia_widgets::{TimeField, WidgetTextsExt, WidgetsExt, ZonedDatePicker};
use bails::{
    App, Button, Component, ComponentExt, FeedbackPanel, Form, Label, Mode, Page, PageContext, Result, Texts, lens,
    template,
};
use bails_test::Tester;
use chrono::{DateTime, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

#[template("templates/time_fields.html")]
struct TimesView;

#[derive(Default, Serialize, Deserialize)]
struct Times {
    opens: Option<NaiveTime>,
    closes: Option<NaiveTime>,
    starts: Option<DateTime<Utc>>,
    ends: Option<DateTime<Utc>>,
    zone: String,
}

fn zone(times: &Times) -> Tz {
    times.zone.parse().unwrap_or(Tz::UTC)
}

fn utc(text: &str) -> DateTime<Utc> {
    text.parse().expect("a moment")
}

struct TimesPage;

impl Page for TimesPage {
    type Params = ();
    type State = Times;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Times> {
        Ok(Times {
            opens: NaiveTime::from_hms_opt(14, 30, 0),
            starts: Some(utc("2027-01-05T08:15:00Z")),
            zone: "Europe/Madrid".into(),
            ..Times::default()
        })
    }

    fn build(_times: &Times) -> Box<dyn Component<Times>> {
        Box::new(TimesView {
            opens_shown: Label::new(|times: &Times| times.opens.map(|time| time.to_string()).unwrap_or_default()),
            starts_shown: Label::new(|times: &Times| times.starts.map(|at| at.to_rfc3339()).unwrap_or_default()),
            ends_shown: Label::new(|times: &Times| times.ends.map(|at| at.to_rfc3339()).unwrap_or_default()),
            messages: FeedbackPanel::new().with_markup_id(),
            form: Form::new(times_view::Form {
                opens: TimeField::new(lens!(Times => opens))
                    .required()
                    .min("07:00")
                    .max(NaiveTime::from_hms_opt(20, 0, 0).unwrap())
                    .minute_step(15),
                closes: TimeField::new(lens!(Times => closes)).hour12(false),
                starts: ZonedDatePicker::new(lens!(Times => starts), zone)
                    .min(utc("2027-01-01T00:00:00Z"))
                    .max(Tz::Europe__Madrid.with_ymd_and_hms(2027, 12, 31, 23, 0, 0).unwrap()),
                ends: ZonedDatePicker::new(lens!(Times => ends), zone).earlier_when_twice(),
                save: Button::new(|_: &mut Times, cx| cx.success("Saved.")),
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
        .mount::<TimesPage>("/times")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn times(language: &str) -> Tester {
    let mut tester = Tester::new(app());
    tester.set_header(ACCEPT_LANGUAGE, language);
    tester.start::<TimesPage>(()).await;
    tester
}

/// The outer HTML of the field at `path`, without the paths of development.
fn written(tester: &Tester, path: &str) -> String {
    let html = tester.element(path).expect("the field is there").html().to_owned();
    html.replace(&format!(r#" bails:path="{path}""#), "")
}

// The time field.

#[tokio::test]
async fn a_time_field_writes_its_input_and_the_clock_holding_its_time() {
    let tester = times("en").await;

    assert_eq!(
        written(&tester, "form:opens"),
        concat!(
            r#"<div class="antilia-datepicker antilia-timefield" id="bails-form:opens" data-antilia-timefield="" "#,
            r#"data-am="AM" data-pm="PM">"#,
            r#"<input type="time" bails:id="opens" min="07:00" max="20:00" step="900" id="bails-form:opens-control" "#,
            r#"name="opens" value="14:30" aria-required="true" class="antilia-datepicker-native">"#,
            r#"<div class="antilia-datepicker-clock" role="group"><input class="antilia-datepicker-hour" "#,
            r#"type="number" inputmode="numeric" min="1" max="12" step="1" aria-label="Hour" title="Hour" value="2">"#,
            r#"<span class="antilia-datepicker-colon">:</span><input class="antilia-datepicker-minute" "#,
            r#"type="number" inputmode="numeric" min="0" max="59" step="15" aria-label="Minute" title="Minute" "#,
            r#"value="30"><button class="antilia-datepicker-period" type="button" data-period="pm">PM</button>"#,
            r#"</div></div>"#,
        )
    );

    // A clock of 24 hours, the template's <input> with no type, and no time.
    let closes = written(&tester, "form:closes");
    for part in [
        r#"<div class="antilia-datepicker antilia-timefield" id="bails-form:closes" data-antilia-timefield="">"#,
        r#"<input bails:id="closes" type="time" step="60" id="bails-form:closes-control" name="closes" value="" "#,
        r#"min="0" max="23" step="1" aria-label="Hour" title="Hour">"#,
    ] {
        assert!(closes.contains(part), "{part} in {closes}");
    }
    assert!(!closes.contains("antilia-datepicker-period"), "{closes}");
}

#[tokio::test]
async fn the_clock_has_the_hours_of_the_language_s_region() {
    let tester = times("es").await;
    let opens = written(&tester, "form:opens");
    for part in [
        r#"data-antilia-timefield="">"#,
        r#"min="0" max="23" step="1" aria-label="Hora" title="Hora" value="14">"#,
    ] {
        assert!(opens.contains(part), "{part} in {opens}");
    }
    assert!(!opens.contains("antilia-datepicker-period"), "{opens}");
}

#[tokio::test]
async fn the_page_loads_the_time_field_s_module_and_style_sheets() {
    let tester = times("en").await;
    let html = tester.html();
    for asset in [
        "widgets/modules/time-field-",
        "widgets/time-field-",
        "widgets/date-picker-",
    ] {
        assert!(html.contains(asset), "{asset}");
    }
}

#[tokio::test]
async fn the_server_takes_only_times_strictly_and_in_the_range() {
    let mut tester = times("en").await;

    for sent in [
        "9:30",
        "24:00",
        "09:60",
        "09:30:00.5",
        "0930",
        "09:30Z",
        "2pm",
        "14:30:00:00",
    ] {
        tester.form("form").fill("opens", sent).submit_with("save").await;
        tester.assert_feedback("messages", &["opens must be a time, such as 14:30."]);
    }
    tester.form("form").fill("opens", "").submit_with("save").await;
    tester.assert_feedback("messages", &["opens is required."]);
    tester.assert_text("opens-shown", "14:30:00");

    tester.form("form").fill("opens", "06:59").submit_with("save").await;
    tester
        .assert_feedback("messages", &["opens must be 7:00 AM or later."])
        .assert_value("form:opens", "06:59");
    assert!(written(&tester, "form:opens").contains("antilia-datepicker-invalid"));
    tester.form("form").fill("opens", "20:00:01").submit_with("save").await;
    tester.assert_feedback("messages", &["opens must be 8:00 PM or earlier."]);
    tester.assert_text("opens-shown", "14:30:00");

    tester
        .form("form")
        .fill("opens", "  20:00 ")
        .fill("closes", "23:59:30")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("opens-shown", "20:00:00")
        .assert_value("form:closes", "23:59:30");
}

#[tokio::test]
async fn the_form_works_without_the_client() {
    let mut tester = times("en").await;
    tester.set_javascript(false);
    tester.form("form").fill("opens", "08:45").submit_with("save").await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("opens-shown", "08:45:00");
}

// The zoned date picker.

#[tokio::test]
async fn a_zoned_date_picker_shows_the_moment_on_the_zone_s_clock_and_the_zone() {
    let tester = times("en").await;
    let starts = written(&tester, "form:starts");
    for part in [
        r#"<div class="antilia-datepicker antilia-datepicker-time antilia-datepicker-zoned" id="bails-form:starts" "#,
        // the first and last moments on the zone's clock
        r#"data-min="2027-01-01T01:00" data-max="2027-12-31T23:00" "#,
        r#"<input type="datetime-local" bails:id="starts" min="2027-01-01T01:00" max="2027-12-31T23:00" "#,
        // 08:15 in UTC is 09:15 in Madrid in winter
        r#"name="starts" value="2027-01-05T09:15" class="antilia-datepicker-native">"#,
        r#"value="01/05/2027, 09:15 AM" aria-describedby="bails-form:starts-control-zone">"#,
        r#"</div><span class="antilia-datepicker-zone" id="bails-form:starts-control-zone">Europe/Madrid</span>"#,
        // no Now, which is the browser's clock's
        r#"<div class="antilia-datepicker-footer"><button class="antilia-datepicker-clear" type="button">Clear"#,
    ] {
        assert!(starts.contains(part), "{part} in {starts}");
    }
    assert!(!starts.contains("antilia-datepicker-today"), "{starts}");

    let ends = written(&tester, "form:ends");
    assert!(
        ends.contains(
            r#"<input bails:id="ends" aria-describedby="ends-hint" type="datetime-local" id="bails-form:ends-control" name="ends" value="""#
        ),
        "{ends}"
    );
    assert!(
        ends.contains(r#" value="" aria-describedby="ends-hint bails-form:ends-control-zone">"#),
        "the box names its hint and its zone: {ends}"
    );
}

#[tokio::test]
async fn a_zoned_date_picker_converts_the_zone_s_time_to_the_moment() {
    let mut tester = times("en").await;

    // Summer time: 2 hours ahead of UTC.
    tester
        .form("form")
        .fill("starts", "2027-07-01T18:30")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("starts-shown", "2027-07-01T16:30:00+00:00")
        .assert_value("form:starts", "2027-07-01T18:30");

    for sent in [
        "2027-07-01T18:30Z",
        "2027-07-01T18:30+02:00",
        "2027-07-01",
        "2027-07-01 18:30",
        "now",
    ] {
        tester.form("form").fill("starts", sent).submit_with("save").await;
        tester.assert_feedback(
            "messages",
            &["starts must be a date and a time, such as 2026-12-31T14:30."],
        );
    }
    tester.assert_text("starts-shown", "2027-07-01T16:30:00+00:00");
}

#[tokio::test]
async fn the_first_and_last_moments_are_compared_as_moments() {
    let mut tester = times("en").await;

    // 00:30 in Madrid is 23:30 of the day before in UTC, before the first moment.
    tester
        .form("form")
        .fill("starts", "2027-01-01T00:30")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["starts must be 01/01/2027, 01:00 AM or later."]);
    tester
        .form("form")
        .fill("starts", "2027-12-31T23:00:01")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["starts must be 12/31/2027, 11:00 PM or earlier."]);
    tester
        .form("form")
        .fill("starts", "2027-01-01T01:00")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("starts-shown", "2027-01-01T00:00:00+00:00");
}

#[tokio::test]
async fn a_time_the_clocks_skip_is_refused_and_one_they_go_through_twice_is_refused_or_the_earlier() {
    let mut tester = times("en").await;

    // On 2027-03-28 Madrid's clocks go from 02:00 to 03:00; on 2027-10-31 from 03:00 back to 02:00.
    tester
        .form("form")
        .fill("starts", "2027-03-28T02:30")
        .submit_with("save")
        .await;
    tester.assert_feedback(
        "messages",
        &[
            "starts: 03/28/2027, 02:30 AM does not happen in the time zone Europe/Madrid, as the clocks change; \
             choose another time.",
        ],
    );
    tester
        .form("form")
        .fill("starts", "2027-10-31T02:30")
        .submit_with("save")
        .await;
    tester.assert_feedback(
        "messages",
        &[
            "starts: 10/31/2027, 02:30 AM happens twice in the time zone Europe/Madrid, as the clocks change; \
             choose which of the two, or another time.",
        ],
    );
    tester.assert_text("starts-shown", "2027-01-05T08:15:00+00:00");

    tester
        .form("form")
        .fill("starts", "")
        .fill("ends", "2027-10-31T02:30")
        .submit_with("save")
        .await;
    // The earlier is still summer time, 2 hours ahead of UTC.
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("starts-shown", "")
        .assert_text("ends-shown", "2027-10-31T00:30:00+00:00")
        .assert_value("form:ends", "2027-10-31T02:30");
}

#[tokio::test]
async fn a_time_the_clocks_go_through_twice_offers_both_moments_and_keeps_the_one_there_was() {
    let mut tester = times("en").await;
    let starts = written(&tester, "form:starts");
    assert!(!starts.contains("antilia-datepicker-twice"), "{starts}");

    // Refused, the picker shows both, with neither chosen.
    tester
        .form("form")
        .fill("starts", "2027-10-31T02:30")
        .submit_with("save")
        .await;
    let starts = written(&tester, "form:starts");
    for part in [
        r#"value="2027-10-31T02:30" class="antilia-datepicker-native"#,
        concat!(
            r#"<span class="antilia-datepicker-twice" role="radiogroup" "#,
            r#"aria-labelledby="bails-form:starts-control-zone">"#,
            r#"<label><input type="radio" name="starts" value="2027-10-31T02:30+02:00"> "#,
            r#"10/31/2027, 02:30 AM (UTC+02:00)</label>"#,
            r#"<label><input type="radio" name="starts" value="2027-10-31T02:30+01:00"> "#,
            r#"10/31/2027, 02:30 AM (UTC+01:00)</label></span>"#,
        ),
    ] {
        assert!(starts.contains(part), "{part} in {starts}");
    }

    // The later of the two.
    tester
        .form("form")
        .select("starts", "2027-10-31T02:30+01:00")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("starts-shown", "2027-10-31T01:30:00+00:00");
    let starts = written(&tester, "form:starts");
    assert!(
        starts.contains(r#"value="2027-10-31T02:30+01:00" checked=""> "#),
        "{starts}"
    );

    // Sent again with nothing changed, or the time alone, it is the same moment.
    tester.form("form").submit_with("save").await;
    tester.assert_text("starts-shown", "2027-10-31T01:30:00+00:00");

    // The choice of another time is not this one's.
    tester
        .form("form")
        .fill("starts", "2027-10-31T02:45")
        .submit_with("save")
        .await;
    tester.assert_text("starts-shown", "2027-10-31T01:30:00+00:00");
    assert!(tester.html().contains("02:45 AM happens twice"));
    tester
        .form("form")
        .fill("starts", "2027-10-31T03:30")
        .submit_with("save")
        .await;
    tester.assert_text("starts-shown", "2027-10-31T02:30:00+00:00");

    // Taking the earlier, the picker still keeps the later one the user chose.
    tester
        .form("form")
        .fill("ends", "2027-10-31T02:30")
        .submit_with("save")
        .await;
    tester
        .form("form")
        .select("ends", "2027-10-31T02:30+01:00")
        .submit_with("save")
        .await;
    tester.assert_text("ends-shown", "2027-10-31T01:30:00+00:00");

    // An offset that is neither of the two is no time.
    tester
        .form("form")
        .fill("ends", "2027-10-31T02:30+05:00")
        .submit_with("save")
        .await;
    tester.assert_feedback(
        "messages",
        &["ends must be a date and a time, such as 2026-12-31T14:30."],
    );
    tester.assert_text("ends-shown", "2027-10-31T01:30:00+00:00");
}
