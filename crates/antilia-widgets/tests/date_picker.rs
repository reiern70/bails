//! The date pickers the server draws (#229): around the `<input>` the form sends, a box that shows the date as the
//! page's language writes it, a button and a calendar, a dialog with its header, its clock with a time, and the parts
//! the module copies; the first day of the week and the clock of the language's region; the server's strict reading of
//! ISO dates, and the first and last dates, refused and never moved, by a form and by Ajax, in the messages of the
//! page's language; a disabled date picker; and the form sent without the client. The markup of each state the server
//! writes is that of the contract of `@antilia/rendered` (#400).

mod markup_contract;

use std::collections::BTreeSet;

use antilia_widgets::{DatePicker, WidgetTextsExt, WidgetsExt, ZonedDatePicker};
use bails::{
    App, Button, Component, ComponentExt, FeedbackPanel, Form, Handle, Label, Link, Mode, Page, PageContext, Result,
    Texts, lens, template,
};
use bails_test::Tester;
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use http::StatusCode;
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

const CHANGES: Handle = Handle::new();
const DEPARTURE_SHOWN: Handle = Handle::new();
const FORM_BIRTHDAY: Handle = Handle::new();
const READ_ONLY_FORM: Handle = Handle::new();

#[template("templates/stay.html")]
struct StayView;

#[derive(Default, Serialize, Deserialize)]
struct Stay {
    arrival: Option<NaiveDate>,
    departure: Option<NaiveDateTime>,
    birthday: Option<NaiveDate>,
    locked: bool,
    changes: u32,
}

fn shown<T: ToString>(value: Option<T>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

struct StayPage;

impl Page for StayPage {
    type Params = ();
    type State = Stay;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Stay> {
        Ok(Stay {
            arrival: NaiveDate::from_ymd_opt(2027, 1, 5),
            ..Stay::default()
        })
    }

    fn build(_stay: &Stay) -> Box<dyn Component<Stay>> {
        Box::new(StayView {
            arrival_shown: Label::new(|stay: &Stay| shown(stay.arrival)),
            departure_shown: Label::new(|stay: &Stay| shown(stay.departure)).handle(DEPARTURE_SHOWN),
            changes: Label::new(|stay: &Stay| stay.changes.to_string()).handle(CHANGES),
            birthday_shown: Label::new(|stay: &Stay| shown(stay.birthday)),
            messages: FeedbackPanel::new().with_markup_id(),
            lock: Link::new(|stay: &mut Stay, cx| {
                stay.locked = true;
                cx.add(&FORM_BIRTHDAY);
            }),
            form: Form::new(stay_view::Form {
                arrival: DatePicker::new(lens!(Stay => arrival))
                    .required()
                    .min(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap())
                    .max("2027-12-31"),
                departure: DatePicker::new(lens!(Stay => departure))
                    .min("2027-01-01T09:00")
                    .max("2027-12-31")
                    .configure(|options| options.minute_step = Some(15))
                    .on_update("change", |stay: &mut Stay, cx| {
                        stay.changes += 1;
                        cx.add(&DEPARTURE_SHOWN);
                        cx.add(&CHANGES);
                    }),
                birthday: DatePicker::new(lens!(Stay => birthday))
                    .enabled_when(|stay: &Stay| !stay.locked)
                    .handle(FORM_BIRTHDAY),
                save: Button::new(|_: &mut Stay, cx| cx.success("Saved.")),
            }),
        })
    }
}

#[template("templates/stay_broken.html")]
struct BrokenView;

/// A page whose date picker has a first date that is none, which only `configure` can give it.
struct BrokenPage;

impl Page for BrokenPage {
    type Params = ();
    type State = Stay;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Stay> {
        Ok(Stay::default())
    }

    fn build(_stay: &Stay) -> Box<dyn Component<Stay>> {
        Box::new(BrokenView {
            form: Form::new(broken_view::Form {
                day: DatePicker::new(lens!(Stay => arrival))
                    .configure(|options| options.min = Some("2027-02-30".into())),
            }),
        })
    }
}

#[template("templates/stay_japan.html")]
struct JapanView;

/// A page whose date picker has the calendar of Japan, whatever the request's locale.
struct JapanPage;

impl Page for JapanPage {
    type Params = ();
    type State = Stay;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Stay> {
        Ok(Stay {
            arrival: NaiveDate::from_ymd_opt(2026, 12, 8),
            ..Stay::default()
        })
    }

    fn build(_stay: &Stay) -> Box<dyn Component<Stay>> {
        Box::new(JapanView {
            messages: FeedbackPanel::new(),
            form: Form::new(japan_view::Form {
                day: DatePicker::new(lens!(Stay => arrival))
                    .max("2026-12-31")
                    .configure(|options| options.locale = Some("ja-JP".into())),
            }),
        })
    }
}

/// A page whose date picker's locale is no language tag.
struct NoLocalePage;

impl Page for NoLocalePage {
    type Params = ();
    type State = Stay;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Stay> {
        Ok(Stay::default())
    }

    fn build(_stay: &Stay) -> Box<dyn Component<Stay>> {
        Box::new(BrokenView {
            form: Form::new(broken_view::Form {
                day: DatePicker::new(lens!(Stay => arrival))
                    .configure(|options| options.locale = Some("Spanish of Panama".into())),
            }),
        })
    }
}

#[template("templates/date_picker_readonly.html")]
struct ReadOnlyView;

/// A page whose date picker's `<input>` is `readonly`.
struct ReadOnlyPage;

impl Page for ReadOnlyPage {
    type Params = ();
    type State = Stay;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Stay> {
        Ok(Stay {
            arrival: NaiveDate::from_ymd_opt(2027, 1, 5),
            ..Stay::default()
        })
    }

    fn build(_stay: &Stay) -> Box<dyn Component<Stay>> {
        Box::new(ReadOnlyView {
            form: Form::new(read_only_view::Form {
                day: DatePicker::new(lens!(Stay => arrival)),
            }),
        })
    }
}

#[template("templates/date_picker_readonly_when.html")]
struct ReadOnlyWhenView;

#[derive(Default, Serialize, Deserialize)]
struct Visit {
    day: Option<NaiveDate>,
    moment: Option<DateTime<Utc>>,
    closed: bool,
}

/// A page whose date pickers are `readonly` while the state says so.
struct ReadOnlyWhenPage;

impl Page for ReadOnlyWhenPage {
    type Params = ();
    type State = Visit;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Visit> {
        Ok(Visit::default())
    }

    fn build(_visit: &Visit) -> Box<dyn Component<Visit>> {
        Box::new(ReadOnlyWhenView {
            turn: Link::new(|visit: &mut Visit, cx| {
                visit.closed = !visit.closed;
                for picker in ["day", "fixed", "moment"] {
                    cx.add_inside(&READ_ONLY_FORM, picker);
                }
            }),
            form: Form::new(read_only_when_view::Form {
                day: DatePicker::new(lens!(Visit => day)).set_attribute("readonly", |visit: &Visit| visit.closed),
                fixed: DatePicker::new(lens!(Visit => day)).set_attribute("readonly", |visit: &Visit| visit.closed),
                moment: ZonedDatePicker::new(lens!(Visit => moment), |_: &Visit| Utc)
                    .set_attribute("readonly", |visit: &Visit| visit.closed.then_some("readonly")),
            })
            .handle(READ_ONLY_FORM),
        })
    }
}

#[template("templates/date_picker_contract.html")]
struct ContractView;

/// The dates of the date pickers of the contract's fixtures.
#[derive(Default, Serialize, Deserialize)]
struct Dates {
    birthday: Option<NaiveDate>,
    arrival: Option<NaiveDate>,
    departure: Option<NaiveDateTime>,
    meeting: Option<NaiveDateTime>,
    locked: Option<NaiveDate>,
}

/// A page whose date pickers have the dates and the options of the contract's fixtures.
struct ContractPage;

impl Page for ContractPage {
    type Params = ();
    type State = Dates;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Dates> {
        let fifth = NaiveDate::from_ymd_opt(2027, 1, 5).unwrap();
        Ok(Dates {
            arrival: Some(fifth),
            departure: fifth.and_hms_opt(14, 30, 0),
            meeting: fifth.and_hms_opt(9, 15, 0),
            locked: NaiveDate::from_ymd_opt(2027, 3, 10),
            ..Dates::default()
        })
    }

    fn build(_dates: &Dates) -> Box<dyn Component<Dates>> {
        Box::new(ContractView {
            form: Form::new(contract_view::Form {
                birthday: DatePicker::new(lens!(Dates => birthday)),
                arrival: DatePicker::new(lens!(Dates => arrival))
                    .required()
                    .min(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap())
                    .max("2027-12-31"),
                departure: DatePicker::new(lens!(Dates => departure))
                    .min("2027-01-01T09:00")
                    .max("2027-12-31")
                    .configure(|options| options.minute_step = Some(15)),
                meeting: DatePicker::new(lens!(Dates => meeting)).configure(|options| {
                    options.first_day_of_week = Some(1);
                    options.hour12 = Some(false);
                }),
                locked: DatePicker::new(lens!(Dates => locked)).enabled_when(|_: &Dates| false),
                save: Button::new(|_: &mut Dates, _cx| {}),
            }),
        })
    }
}

fn app() -> App {
    let texts = Texts::builder()
        .add("en", "")
        .add("es", "")
        .add("de", "")
        .widget_texts(&["en", "es", "de"])
        .default_language("en")
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<StayPage>("/stay")
        .mount::<BrokenPage>("/broken")
        .mount::<JapanPage>("/japan")
        .mount::<ReadOnlyPage>("/read-only")
        .mount::<ReadOnlyWhenPage>("/read-only-when")
        .mount::<NoLocalePage>("/no-locale")
        .mount::<ContractPage>("/date-pickers")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build()
}

/// The page, in the language `language`.
async fn stay(language: &str) -> Tester {
    let mut tester = Tester::new(app());
    tester.set_header(ACCEPT_LANGUAGE, language);
    tester.start::<StayPage>(()).await;
    tester
}

/// The outer HTML of the date picker at `path`, without the paths of development.
fn written(tester: &Tester, path: &str) -> String {
    let html = tester
        .element(path)
        .expect("the date picker is there")
        .html()
        .to_owned();
    html.replace(&format!(r#" bails:path="{path}""#), "")
}

// The markup.

#[tokio::test]
async fn a_date_picker_writes_its_input_then_its_field_its_calendar_and_the_parts_the_module_copies() {
    let tester = stay("en").await;

    assert_eq!(
        written(&tester, "form:arrival"),
        concat!(
            r#"<div class="antilia-datepicker" id="bails-form:arrival" data-antilia-datepicker="" "#,
            r#"data-outside-class="antilia-datepicker-outside" data-pattern="MM/dd/yyyy" data-first-day="0" "#,
            r#"data-min="2027-01-01" data-max="2027-12-31" data-day-label="{weekday}, {month} {day}, {year}" "#,
            r#"data-month-title="{month} {year}" data-years-title="{first} – {last}" "#,
            r#"data-previous-month="Previous month" data-next-month="Next month" data-previous-year="Previous year" "#,
            r#"data-next-year="Next year" data-previous-years="Previous years" data-next-years="Next years" "#,
            r#"data-choose-month="Choose month" data-choose-year="Choose year">"#,
            // the form's control, with the same first and last dates, which the client keeps out of sight
            r#"<input type="date" bails:id="arrival" min="2027-01-01" max="2027-12-31" "#,
            r#"id="bails-form:arrival-control" name="arrival" value="2027-01-05" aria-required="true" "#,
            r#"class="antilia-datepicker-native">"#,
            // the box, with no name, and the button that opens the calendar
            r#"<div class="antilia-datepicker-field"><input class="antilia-datepicker-text" "#,
            r#"id="bails-form:arrival-control-text" type="text" autocomplete="off" spellcheck="false" "#,
            r#"maxlength="64" placeholder="mm/dd/yyyy" lang="en" value="01/05/2027" aria-required="true">"#,
            r#"<button class="antilia-datepicker-toggle" type="button" aria-haspopup="dialog" "#,
            r#"aria-expanded="false" aria-controls="bails-form:arrival-control-calendar" aria-label="Choose date" "#,
            r#"title="Choose date"><span class="antilia-datepicker-icon"></span></button></div>"#,
            // the calendar, hidden, with its header, whose title is read as it changes, and its body, empty
            r#"<div class="antilia-datepicker-popup" id="bails-form:arrival-control-calendar" role="dialog" "#,
            r#"aria-modal="true" hidden="" popover="manual"><div class="antilia-datepicker-header">"#,
            r#"<button class="antilia-datepicker-previous" type="button" aria-label="Previous month" "#,
            r#"title="Previous month"></button><button class="antilia-datepicker-title" type="button" "#,
            r#"id="bails-form:arrival-control-title" aria-live="polite" title="Choose month"></button>"#,
            r#"<button class="antilia-datepicker-next" type="button" aria-label="Next month" title="Next month">"#,
            r#"</button></div><div class="antilia-datepicker-body" data-view="days"></div>"#,
            r#"<div class="antilia-datepicker-footer"><button class="antilia-datepicker-today" type="button">Today"#,
            r#"</button><button class="antilia-datepicker-clear" type="button">Clear</button></div></div>"#,
            // the parts the module copies, and the names as text
            r#"<template><table class="antilia-datepicker-days" role="grid"><thead><tr><th scope="col"></th></tr>"#,
            r#"</thead><tbody><tr><td role="gridcell"><button class="antilia-datepicker-day" type="button">"#,
            r#"</button></td></tr></tbody></table><div class="antilia-datepicker-months"></div>"#,
            r#"<button class="antilia-datepicker-month" type="button"></button>"#,
            r#"<div class="antilia-datepicker-years"></div><button class="antilia-datepicker-year" type="button">"#,
            r#"</button><ol data-months=""><li>January</li><li>February</li><li>March</li><li>April</li>"#,
            r#"<li>May</li><li>June</li><li>July</li><li>August</li><li>September</li><li>October</li>"#,
            r#"<li>November</li><li>December</li></ol><ol data-months-short=""><li>Jan</li><li>Feb</li>"#,
            r#"<li>Mar</li><li>Apr</li><li>May</li><li>Jun</li><li>Jul</li><li>Aug</li><li>Sep</li><li>Oct</li>"#,
            r#"<li>Nov</li><li>Dec</li></ol><ol data-weekdays=""><li>Sunday</li><li>Monday</li>"#,
            r#"<li>Tuesday</li><li>Wednesday</li><li>Thursday</li><li>Friday</li><li>Saturday</li></ol>"#,
            r#"<ol data-weekdays-short=""><li>Sun</li><li>Mon</li><li>Tue</li><li>Wed</li><li>Thu</li>"#,
            r#"<li>Fri</li><li>Sat</li></ol></template></div>"#,
        )
    );
}

#[tokio::test]
async fn a_picker_of_a_time_has_a_clock_of_12_hours_in_english_and_of_24_in_spanish() {
    let tester = stay("en").await;
    let departure = written(&tester, "form:departure");
    for part in [
        r#"<div class="antilia-datepicker antilia-datepicker-time" id="bails-form:departure" "#,
        r#"data-pattern="MM/dd/yyyy, hh:mm a" data-am="AM" data-pm="PM" data-step="15" data-first-day="0" "#,
        // a day alone is the whole day as the last date of a time
        r#"data-min="2027-01-01T09:00" data-max="2027-12-31T23:59:59" "#,
        r#"<input type="datetime-local" bails:id="departure" min="2027-01-01T09:00" max="2027-12-31T23:59:59" "#,
        r#"placeholder="mm/dd/yyyy, hh:mm AM/PM" lang="en" value="">"#,
        r#"aria-label="Choose date and time" title="Choose date and time">"#,
        concat!(
            r#"<div class="antilia-datepicker-clock"><input class="antilia-datepicker-hour" type="number" "#,
            r#"inputmode="numeric" min="1" max="12" step="1" aria-label="Hour" title="Hour">"#,
            r#"<span class="antilia-datepicker-colon">:</span><input class="antilia-datepicker-minute" "#,
            r#"type="number" inputmode="numeric" min="0" max="59" step="15" aria-label="Minute" title="Minute">"#,
            r#"<button class="antilia-datepicker-period" type="button"></button></div>"#,
        ),
        concat!(
            r#"<button class="antilia-datepicker-today" type="button">Now</button>"#,
            r#"<button class="antilia-datepicker-clear" type="button">Clear</button>"#,
            r#"<button class="antilia-datepicker-close" type="button">Close</button>"#,
        ),
    ] {
        assert!(departure.contains(part), "{part} in {departure}");
    }

    let tester = stay("es").await;
    let departure = written(&tester, "form:departure");
    for part in [
        r#"data-pattern="dd/MM/yyyy, HH:mm" data-am="a. m." data-pm="p. m." data-step="15" data-first-day="1" "#,
        r#"data-day-label="{weekday}, {day} de {month} de {year}" data-month-title="{month} de {year}" "#,
        r#"placeholder="dd/mm/aaaa, hh:mm" lang="es" value="">"#,
        r#"min="0" max="23" step="1" aria-label="Hora" title="Hora">"#,
        r#"<ol data-weekdays=""><li>domingo</li><li>lunes</li>"#,
        r#"<ol data-months-short=""><li>ene</li>"#,
    ] {
        assert!(departure.contains(part), "{part} in {departure}");
    }
    assert!(
        !departure.contains("antilia-datepicker-period"),
        "no AM and PM: {departure}"
    );
}

#[tokio::test]
async fn the_box_writes_the_date_as_the_page_s_language_does() {
    let mut tester = stay("en").await;
    tester
        .form("form")
        .fill("arrival", "2027-03-14")
        .fill("departure", "2027-03-21T18:30")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["Saved."]);
    let shown = |tester: &Tester, path: &str| {
        let html = written(tester, path);
        let start = html.find(r#"class="antilia-datepicker-text""#).unwrap();
        let value = &html[start..];
        let value = &value[value.find(" value=\"").unwrap() + 8..];
        value[..value.find('"').unwrap()].to_owned()
    };
    assert_eq!(shown(&tester, "form:arrival"), "03/14/2027");
    assert_eq!(shown(&tester, "form:departure"), "03/21/2027, 06:30 PM");

    let mut tester = stay("de").await;
    tester
        .form("form")
        .fill("arrival", "2027-03-14")
        .fill("departure", "2027-03-21T18:30")
        .submit_with("save")
        .await;
    assert_eq!(shown(&tester, "form:arrival"), "14.03.2027");
    assert_eq!(shown(&tester, "form:departure"), "21.03.2027, 18:30");
    assert!(written(&tester, "form:arrival").contains(r#"placeholder="TT.MM.JJJJ" lang="de""#));
}

#[tokio::test]
async fn the_page_loads_the_module_and_the_style_sheets_but_no_widget_script() {
    let tester = stay("en").await;

    let head = tester.head();
    let urls: Vec<&str> = head.iter().map(|item| item.url.as_str()).collect();
    for wanted in [
        "/widgets/modules/date-picker-",
        "/widgets/server/date-picker-",
        "/widgets/date-picker-",
    ] {
        assert!(urls.iter().any(|url| url.contains(wanted)), "{wanted} in {urls:?}");
    }
    assert!(
        !urls
            .iter()
            .any(|url| url.contains("/widgets/date-picker-") && url.ends_with(".js")),
        "the browser draws no date picker: {urls:?}"
    );
    tester.assert_not_contains("data-antilia-options");
}

// What the server takes.

#[tokio::test]
async fn the_server_takes_only_iso_dates_strictly() {
    let mut tester = stay("en").await;

    for (sent, message) in [
        ("0000-01-01", "arrival must be a date, such as 2026-12-31."),
        ("2027-1-05", "arrival must be a date, such as 2026-12-31."),
        ("+12027-01-01", "arrival must be a date, such as 2026-12-31."),
        ("2027-02-30", "arrival must be a date, such as 2026-12-31."),
        ("01/05/2027", "arrival must be a date, such as 2026-12-31."),
        ("2027-01-05Z", "arrival must be a date, such as 2026-12-31."),
        ("２０２７-01-05", "arrival must be a date, such as 2026-12-31."),
        ("2027-01-05                                ", "Saved."),
    ] {
        tester.form("form").fill("arrival", sent).submit_with("save").await;
        tester.assert_feedback("messages", &[message]);
    }
    tester.assert_text("arrival-shown", "2027-01-05");

    for sent in [
        "2027-03-21T18:30+01:00",
        "2027-03-21T18:30:00.5",
        "2027-03-21 18:30",
        "2027-03-21T24:00",
        "2027-03-21T18",
    ] {
        tester.form("form").fill("departure", sent).submit_with("save").await;
        tester.assert_feedback(
            "messages",
            &["departure must be a date and a time, such as 2026-12-31T14:30."],
        );
    }
    tester.assert_text("departure-shown", "");

    // Longer input is no date, whatever it holds, and its message quotes none of it.
    let long = format!("2027-01-05{}", "é".repeat(40));
    tester
        .form("form")
        .fill("arrival", &long)
        .fill("departure", "")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["arrival must be a date, such as 2026-12-31."]);

    // Seconds are a time's too.
    tester
        .form("form")
        .fill("arrival", "2027-01-05")
        .fill("departure", "2027-03-21T18:30:15")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("departure-shown", "2027-03-21 18:30:15")
        .assert_value("form:departure", "2027-03-21T18:30:15");
}

#[tokio::test]
async fn a_date_out_of_the_range_is_refused_never_moved_into_it() {
    let mut tester = stay("en").await;

    tester
        .form("form")
        .fill("arrival", "2026-12-31")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["arrival must be 01/01/2027 or later."])
        .assert_text("arrival-shown", "2027-01-05")
        .assert_value("form:arrival", "2026-12-31");
    let arrival = written(&tester, "form:arrival");
    assert!(
        arrival.starts_with(r#"<div class="antilia-datepicker antilia-datepicker-invalid" "#),
        "{arrival}"
    );
    assert!(
        arrival.contains(r#"class="antilia-datepicker-native bails-invalid" aria-invalid="true">"#),
        "{arrival}"
    );
    assert!(
        arrival.contains(r#"value="12/31/2026" aria-required="true" aria-invalid="true">"#),
        "the box shows the date refused: {arrival}"
    );

    tester
        .form("form")
        .fill("arrival", "2028-01-01")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["arrival must be 12/31/2027 or earlier."]);

    // The last day of a time is the whole day; its first time is the time.
    tester
        .form("form")
        .fill("arrival", "2027-12-31")
        .fill("departure", "2027-12-31T23:59")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("arrival-shown", "2027-12-31")
        .assert_text("departure-shown", "2027-12-31 23:59:00");
    tester
        .form("form")
        .fill("departure", "2027-01-01T08:45")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["departure must be 01/01/2027, 09:00 AM or later."]);

    let mut tester = stay("es").await;
    tester
        .form("form")
        .fill("arrival", "2026-12-31")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["arrival debe ser el 01/01/2027 o después."]);
}

#[tokio::test]
async fn a_change_by_ajax_is_taken_in_the_range_and_refused_out_of_it() {
    let mut tester = stay("en").await;

    tester
        .fire_with("form:departure", "change", &[("departure", "2027-04-02T09:15")])
        .await;
    tester
        .assert_updated("departure-shown")
        .assert_text("departure-shown", "2027-04-02 09:15:00")
        .assert_text("changes", "1")
        .assert_not_updated("form:departure");

    // Out of the range, or no date, as a forged request sends it: the state keeps its date.
    for sent in ["2028-01-01T00:00", "2027-04-02", "tomorrow"] {
        tester
            .fire_with("form:departure", "change", &[("departure", sent)])
            .await;
        tester.assert_text("changes", "1");
    }
    tester.fire_with("form:departure", "change", &[("departure", "")]).await;
    tester.assert_text("departure-shown", "").assert_text("changes", "2");
}

#[tokio::test]
async fn an_empty_date_picker_that_is_required_is_refused() {
    let mut tester = stay("en").await;

    tester.form("form").fill("arrival", "").submit_with("save").await;
    tester
        .assert_feedback("messages", &["arrival is required."])
        .assert_text("arrival-shown", "2027-01-05");
}

#[tokio::test]
async fn a_disabled_date_picker_disables_its_input_its_box_and_its_button() {
    let mut tester = stay("en").await;

    tester.click("lock").await;
    tester.assert_updated("form:birthday");
    let birthday = written(&tester, "form:birthday");
    for part in [
        r#"<div class="antilia-datepicker antilia-datepicker-disabled" id="bails-form:birthday" "#,
        r#"name="birthday" value="" disabled="" class="antilia-datepicker-native">"#,
        r#"lang="en" value="" disabled="">"#,
        r#"title="Choose date" disabled=""><span class="antilia-datepicker-icon">"#,
    ] {
        assert!(birthday.contains(part), "{part} in {birthday}");
    }

    // The form leaves it out, as the browser does a disabled field.
    tester.form("form").submit_with("save").await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("birthday-shown", "");
}

#[tokio::test]
async fn a_readonly_date_picker_has_a_readonly_box_and_a_disabled_button() {
    let mut tester = Tester::new(app());
    tester.set_header(ACCEPT_LANGUAGE, "en");
    tester.start::<ReadOnlyPage>(()).await;
    let day = written(&tester, "form:day");
    for part in [
        r#"lang="en" value="01/05/2027" aria-describedby="day-hint" readonly="">"#,
        r#"title="Choose date" disabled=""><span class="antilia-datepicker-icon">"#,
    ] {
        assert!(day.contains(part), "{part} in {day}");
    }
    assert!(!day.contains("antilia-datepicker-disabled"), "{day}");
}

#[tokio::test]
async fn the_state_makes_a_date_picker_readonly_and_back() {
    let mut tester = Tester::new(app());
    tester.set_header(ACCEPT_LANGUAGE, "en");
    tester.start::<ReadOnlyWhenPage>(()).await;
    // The template's `readonly` of `fixed` goes while the state says no.
    for closed in [false, true, false] {
        for path in ["form:day", "form:fixed", "form:moment"] {
            let picker = written(&tester, path);
            let (wrapper, rest) = picker.split_once('>').expect("the wrapper");
            assert!(!wrapper.contains("readonly"), "{wrapper}");
            let (control, rest) = rest.split_once('>').expect("the control");
            assert_eq!(control.contains(" readonly"), closed, "{control}");
            let (field, _) = rest.split_once("antilia-datepicker-popup").expect("the field");
            assert_eq!(field.contains(r#" readonly="">"#), closed, "{field}");
            assert_eq!(field.contains(r#" disabled="">"#), closed, "{field}");
        }
        tester.click("turn").await;
        tester.assert_updated("form:day");
    }
}

#[tokio::test]
async fn the_form_works_without_the_client() {
    let mut tester = stay("en").await;
    tester.set_javascript(false);

    tester
        .form("form")
        .fill("arrival", "2027-05-01")
        .fill("departure", "2027-05-03T10:00")
        .fill("birthday", "1990-02-28")
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("arrival-shown", "2027-05-01")
        .assert_text("departure-shown", "2027-05-03 10:00:00")
        .assert_text("birthday-shown", "1990-02-28");
}

// The request's locale.

#[tokio::test]
async fn the_weeks_and_the_clock_are_the_region_s_the_browser_asks_for() {
    // A browser in Panama asks for es-PA: the page is in Spanish, its weeks start on Sunday and its clock has 12 hours.
    let tester = stay("es-PA,es;q=0.9").await;
    let departure = written(&tester, "form:departure");
    for part in [
        r#"data-pattern="dd/MM/yyyy, hh:mm a" data-am="a. m." data-pm="p. m." data-step="15" data-first-day="0" "#,
        r#"placeholder="dd/mm/aaaa, hh:mm a. m./p. m." lang="es" value="">"#,
        r#"min="1" max="12" step="1" aria-label="Hora" title="Hora">"#,
        r#"<button class="antilia-datepicker-period" type="button"></button>"#,
        r#"<ol data-weekdays=""><li>domingo</li><li>lunes</li>"#,
    ] {
        assert!(departure.contains(part), "{part} in {departure}");
    }
    let arrival = written(&tester, "form:arrival");
    assert!(arrival.contains(r#"data-pattern="dd/MM/yyyy" "#), "{arrival}");
    assert!(arrival.contains(r#"data-first-day="0" "#), "{arrival}");

    // Spain's start on Monday, of 24 hours, as a Spanish page's with no region.
    let tester = stay("es-ES,es;q=0.9").await;
    let departure = written(&tester, "form:departure");
    assert!(
        departure.contains(r#"data-pattern="dd/MM/yyyy, HH:mm" "#),
        "{departure}"
    );
    assert!(departure.contains(r#"data-first-day="1" "#), "{departure}");
}

#[tokio::test]
async fn the_locale_of_the_options_gives_the_calendar_whatever_the_request_s() {
    let mut tester = Tester::new(app());
    tester.set_header(ACCEPT_LANGUAGE, "es");

    tester.start::<JapanPage>(()).await;

    tester.assert_status(StatusCode::OK);
    let day = written(&tester, "form:day");
    for part in [
        r#"data-pattern="yyyy/MM/dd" data-first-day="0" "#,
        r#"data-month-title="{year}年{month}" "#,
        // The symbols and the labels are the page's language's.
        r#"placeholder="aaaa/mm/dd" lang="ja-JP" value="2026/12/08""#,
        r#"title="Mes anterior""#,
        r#"<ol data-weekdays=""><li>日曜日</li><li>月曜日</li>"#,
        "<li>12月</li>",
        // The form sends ISO text.
        r#"value="2026-12-08""#,
    ] {
        assert!(day.contains(part), "{part} in {day}");
    }
}

#[tokio::test]
async fn a_date_refused_is_told_as_the_locale_of_the_options_writes_it() {
    let mut tester = Tester::new(app());
    tester.start::<JapanPage>(()).await;

    tester.form("form").fill("day", "2027-01-05").submit().await;

    tester.assert_feedback("messages", &["day must be 2026/12/31 or earlier."]);
}

// Mistakes of the application.

#[tokio::test]
async fn a_locale_that_is_no_language_tag_fails_the_page() {
    let mut tester = Tester::new(app());

    tester.start::<NoLocalePage>(()).await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(tester.html().contains("Spanish of Panama"), "{}", tester.html());
}

#[tokio::test]
async fn a_first_date_that_is_none_fails_the_page() {
    let mut tester = Tester::new(app());

    tester.start::<BrokenPage>(()).await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(tester.html().contains("2027-02-30"), "{}", tester.html());
}

#[test]
#[should_panic(expected = "the max of a DatePicker must be a date such as 2027-01-31")]
fn a_last_date_that_is_none_is_refused_as_the_picker_is_built() {
    let _ = DatePicker::<_, Option<NaiveDate>>::new(lens!(Stay => arrival)).max("31/12/2027");
}

/// The states the server writes, each with a fixture of the contract and the date picker of the page that is it; the
/// others, `open`, `open-up`, `months`, `years`, `time-open`, `outside` and `unreadable`, are the module's, which the
/// browser test checks.
const WRITTEN: [(&str, &str, &str); 6] = [
    ("empty", "empty.html", "#birthday"),
    ("chosen", "chosen.html", "#arrival"),
    ("time", "time.html", "#departure"),
    ("time-24", "time-24.html", "#meeting"),
    ("disabled", "disabled.html", "#locked"),
    ("no-script", "no-script.html", "#arrival"),
];

/// The states the module leaves the date pickers in.
const SHOWN: [&str; 7] = [
    "open",
    "open-up",
    "months",
    "years",
    "time-open",
    "outside",
    "unreadable",
];

/// The page of the contract's date pickers, in English.
async fn contract_page() -> Tester {
    let mut tester = Tester::new(app());
    tester.set_header(ACCEPT_LANGUAGE, "en");
    tester.start::<ContractPage>(()).await;
    tester
}

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let contract = markup_contract::contract("date-picker");
    let mut tester = contract_page().await;
    let html = tester.html().to_owned();

    for (state, fixture, element) in WRITTEN {
        assert_eq!(
            markup_contract::check(&contract, state, fixture, &html, element),
            Vec::<String>::new(),
            "{state}: {fixture} in {html}"
        );
    }

    // A date before the first: Bails marks the refused field with its own class besides the contract's.
    tester
        .form("form")
        .fill("arrival", "2026-12-31")
        .submit_with("save")
        .await;
    let refused = tester.html().replace(" bails-invalid", "");
    assert_eq!(
        markup_contract::check(&contract, "refused", "refused.html", &refused, "#arrival"),
        Vec::<String>::new(),
        "refused: refused.html in {refused}"
    );

    let written: BTreeSet<(&str, &str)> = WRITTEN.iter().map(|(state, fixture, _)| (*state, *fixture)).collect();
    for (state, expected) in &contract.states {
        for fixture in &expected.fixtures {
            assert!(
                state == "refused"
                    || SHOWN.contains(&state.as_str())
                    || written.contains(&(state.as_str(), fixture.as_str())),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}

#[tokio::test]
async fn a_date_picker_that_breaks_the_contract_fails_its_check() {
    let contract = markup_contract::contract("date-picker");
    let html = contract_page().await.html().to_owned();
    let check = |page: &str, state: &str, name: &str, element: &str| {
        markup_contract::check(&contract, state, name, page, element)
    };

    assert_eq!(
        check(
            &html.replacen(r#"data-first-day="0""#, r#"data-antilia-week="0""#, 1),
            "empty",
            "empty.html",
            "#birthday"
        )[..2],
        [
            "root has no data-first-day",
            "root has data-antilia-week, which the contract does not name",
        ]
    );
    assert!(
        check(
            &html.replacen(r#"value="2027-01-05""#, r#"value="2027-01-06""#, 1),
            "chosen",
            "chosen.html",
            "#arrival"
        )
        .iter()
        .any(|problem| problem.contains("2027-01-06")),
        "a date the fixture has not"
    );
    assert!(
        check(
            &html.replacen("<li>January</li>", "<li>Januar</li>", 1),
            "empty",
            "empty.html",
            "#birthday"
        )
        .iter()
        .any(|problem| problem.contains("Januar")),
        "a month's name the fixture has not"
    );
}
