//! The calendar of events (#1889): its month, its week and its day, what its links change, the events side by
//! side, and what it refuses.

use antilia_widgets::{CalendarEvent, CalendarView, EventCalendar, EventCalendarState, WidgetTextsExt};
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_test::{StatusCode, Tester};
use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

const CHOSEN: Handle = Handle::new();

#[template("templates/event_calendar.html")]
struct AgendaView;

#[derive(Serialize, Deserialize)]
struct Agenda {
    calendar: EventCalendarState,
    chosen: String,
}

fn day(text: &str) -> NaiveDate {
    text.parse().expect("a day")
}

fn at(text: &str) -> NaiveDateTime {
    text.parse().expect("a moment")
}

fn events(_: &Agenda) -> Vec<CalendarEvent> {
    let meeting = |title: &str, start: &str, end: &str| {
        CalendarEvent::new(
            title,
            at(&format!("2026-12-{start}:00")),
            at(&format!("2026-12-{end}:00")),
        )
        .key(title)
    };
    vec![
        meeting("Review <b>", "29T09:30", "29T10:15"),
        meeting("Standup", "29T09:00", "29T10:00").class("team"),
        meeting("Lunch", "29T13:00", "29T14:00"),
        meeting("Dinner", "29T20:00", "29T22:30"),
        meeting("Flight", "30T22:00", "31T06:00"),
        CalendarEvent::all_day("Holidays", day("2026-12-24"), day("2026-12-29")),
        CalendarEvent::new("Far away", at("2027-05-01T09:00:00"), at("2027-05-01T10:00:00")).key("far"),
    ]
}

struct AgendaPage;

impl Page for AgendaPage {
    type Params = ();
    type State = Agenda;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Agenda> {
        Ok(Agenda {
            calendar: EventCalendarState::new(day("2026-12-15")),
            chosen: String::new(),
        })
    }

    fn build(_agenda: &Agenda) -> Box<dyn Component<Agenda>> {
        Box::new(AgendaView {
            calendar: EventCalendar::new(lens!(Agenda => calendar), events)
                .today(|_| day("2026-12-29"))
                .on_click(|agenda: &mut Agenda, key: &str, cx| {
                    key.clone_into(&mut agenda.chosen);
                    cx.add(&CHOSEN);
                    Ok(())
                }),
            chosen: Label::new(|agenda: &Agenda| agenda.chosen.clone()).handle(CHOSEN),
        })
    }
}

async fn page() -> Tester {
    let texts = Texts::builder().widget_texts(&["en"]).build().expect("the texts read");
    let app = App::builder()
        .mount::<AgendaPage>("/agenda")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    // Weeks from Monday, and a clock of 24 hours.
    tester.set_header(http::header::ACCEPT_LANGUAGE, "en-GB");
    tester.start::<AgendaPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester) -> String {
    let element = tester.element("calendar").expect("the calendar is there");
    element.html().to_owned()
}

/// The URL of the calendar's link that sends `event`, as the browser follows it.
fn link(tester: &Tester, event: &str) -> String {
    let target = format!("e=calendar.{event}~");
    let html = written(tester);
    html.split("href=\"")
        .skip(1)
        .map(|rest| rest[..rest.find('"').expect("the href ends")].replace("&amp;", "&"))
        .find(|href| href.contains(&target))
        .unwrap_or_else(|| panic!("no link {event} in {html}"))
}

/// Follows the link that sends `event`, as a browser without JavaScript.
async fn follow(tester: &mut Tester, event: &str) {
    let url = link(tester, event);
    tester.get(&url).await;
    tester.assert_status(StatusCode::OK);
}

fn event_of(key: &str) -> String {
    let hex: String = key.bytes().map(|byte| format!("{byte:02x}")).collect();
    format!("event-{hex}")
}

/// What the cell of the day `number` of December holds.
fn cell(html: &str, number: &str) -> String {
    html.split("<td class=\"antilia-event-calendar-cell")
        .skip(1)
        .find(|cell| cell.contains(&format!("December {number}, 2026\"")))
        .unwrap_or_else(|| panic!("no day {number} in {html}"))
        .to_owned()
}

#[tokio::test]
async fn a_month_shows_its_weeks_and_the_first_events_of_each_day() {
    let tester = page().await;
    let html = written(&tester);
    assert!(html.contains("aria-live=\"polite\">December 2026</div>"), "{html}");
    assert_eq!(html.matches("<td class=\"antilia-event-calendar-cell").count(), 35);
    assert!(
        html.contains(
            "<th scope=\"col\"><abbr title=\"Monday\">Mon</abbr></th><th scope=\"col\"><abbr title=\"Tuesday\">"
        ),
        "{html}"
    );
    assert_eq!(html.matches("antilia-event-calendar--other").count(), 4, "{html}");
    let busy = cell(&html, "29");
    assert!(busy.starts_with(" antilia-event-calendar--today\""), "{busy}");
    assert!(busy.contains("aria-label=\"Tuesday, December 29, 2026\""), "{busy}");
    assert!(busy.contains(">Holidays</span>"), "no link without a key: {busy}");
    assert!(busy.contains("09:00</span> Standup</a>"), "{busy}");
    assert!(busy.contains("Review &lt;b&gt;</a>"), "{busy}");
    assert!(!busy.contains("Lunch"), "{busy}");
    assert!(busy.contains(">2 more</a>"), "{busy}");
    // A night is on both of its days, from the start of each.
    assert!(cell(&html, "30").contains("22:00</span> Flight"), "{html}");
    assert!(cell(&html, "31").contains("00:00</span> Flight"), "{html}");
    assert!(!html.contains("Far away") && !html.contains("style="), "{html}");
}

#[tokio::test]
async fn a_week_puts_each_event_at_its_hour_and_those_of_the_same_time_side_by_side() {
    let mut tester = page().await;
    follow(&mut tester, "today").await;
    follow(&mut tester, "view-week").await;
    let html = written(&tester);
    assert!(html.contains(">12/28/2026 – 01/03/2027</div>"), "{html}");
    for place in [
        "antilia-lane-0 antilia-lanes-2 antilia-at-h9 antilia-for-h1\"",
        "antilia-lane-1 antilia-lanes-2 antilia-at-h9 antilia-at-t3 antilia-for-t4 antilia-for-u5\"",
        "antilia-lane-0 antilia-lanes-1 antilia-at-h13 antilia-for-h1\"",
    ] {
        assert!(html.contains(place), "{place} in {html}");
    }
    // From the flight's landing to its take-off, past the hours it shows at least.
    assert_eq!(html.matches("antilia-from-0 antilia-hours-24").count(), 7, "{html}");
    assert!(
        html.contains("Flight <span class=\"antilia-event-calendar-time\">22:00 – 00:00</span>"),
        "{html}"
    );
    assert!(
        html.contains("Flight <span class=\"antilia-event-calendar-time\">00:00 – 06:00</span>"),
        "{html}"
    );
    assert!(html.contains("<th scope=\"row\">All day</th>"), "{html}");
    assert!(html.contains("class=\"antilia-event-calendar-event team\""), "{html}");
    assert!(html.contains("aria-current=\"true\">Week</a>"), "{html}");
}

#[tokio::test]
async fn a_day_shows_the_hours_it_needs_and_the_links_turn_it() {
    let mut tester = page().await;
    follow(&mut tester, "day-20261229").await;
    let html = written(&tester);
    assert!(html.contains(">Tuesday, December 29, 2026</div>"), "{html}");
    // From 8, to the end of the dinner at 22:30.
    assert!(html.contains("antilia-from-8 antilia-hours-15"), "{html}");
    follow(&mut tester, "previous").await;
    let html = written(&tester);
    assert!(html.contains(">Monday, December 28, 2026</div>"), "{html}");
    assert!(html.contains("antilia-from-8 antilia-hours-10"), "{html}");
    follow(&mut tester, "view-month").await;
    follow(&mut tester, "next").await;
    assert!(written(&tester).contains(">January 2027</div>"));
}

#[tokio::test]
async fn a_link_of_an_event_sends_its_key() {
    let mut tester = page().await;
    follow(&mut tester, &event_of("Standup")).await;
    tester.assert_text("chosen", "Standup");
    follow(&mut tester, "day-20261229").await;
    follow(&mut tester, &event_of("Lunch")).await;
    tester.assert_text("chosen", "Lunch");
}

#[tokio::test]
async fn it_refuses_what_it_does_not_show() {
    let far = event_of("far");
    for event in ["view-year", "day-20270501", "day-x", "event-zz", "other", &far] {
        let mut tester = page().await;
        let url = link(&tester, "today").replace("e=calendar.today~", &format!("e=calendar.{event}~"));
        tester.get(&url).await;
        tester.assert_status(StatusCode::FORBIDDEN);
    }
}

#[test]
fn a_state_tells_and_takes_its_view_and_day() {
    let mut state = EventCalendarState::new(day("2026-12-29")).view(CalendarView::Week);
    assert_eq!(state.shown_view(), CalendarView::Week);
    state.show(CalendarView::Day, day("2027-01-02"));
    assert_eq!(
        (state.shown_view(), state.date()),
        (CalendarView::Day, day("2027-01-02"))
    );
}
