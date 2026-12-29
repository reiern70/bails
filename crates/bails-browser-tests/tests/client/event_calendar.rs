//! The calendar of events (#1889) in a browser, under the policy that takes no `style` attribute: each event at its
//! hour and as tall as it is long, those of the same time side by side; and its links, sent by Ajax.

use antilia_widgets::{CalendarEvent, EventCalendar, EventCalendarState, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

const CHOSEN: Handle = Handle::new();

#[template("event_calendar.html")]
struct AgendaView;

#[derive(Serialize, Deserialize)]
struct Agenda {
    calendar: EventCalendarState,
    chosen: String,
}

fn day(day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, day).expect("a day of December")
}

fn at(on: u32, hour: u32, minute: u32) -> NaiveDateTime {
    day(on).and_hms_opt(hour, minute, 0).expect("a time")
}

fn events(_: &Agenda) -> Vec<CalendarEvent> {
    vec![
        CalendarEvent::new("Standup", at(29, 9, 0), at(29, 10, 0)).key("standup"),
        CalendarEvent::new("Review", at(29, 9, 30), at(29, 10, 45)).key("review"),
        CalendarEvent::new("Lunch", at(29, 13, 0), at(29, 14, 0)).key("lunch"),
        CalendarEvent::new("Flight", at(30, 16, 5), at(30, 17, 0)).key("flight"),
        CalendarEvent::all_day("Holidays", day(24), day(29)),
    ]
}

struct AgendaPage;

impl Page for AgendaPage {
    type Params = ();
    type State = Agenda;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Agenda> {
        Ok(Agenda {
            calendar: EventCalendarState::new(day(29)),
            chosen: String::new(),
        })
    }

    fn build(_agenda: &Agenda) -> Box<dyn Component<Agenda>> {
        Box::new(AgendaView {
            calendar: EventCalendar::new(lens!(Agenda => calendar), events)
                .today(|_| day(29))
                .on_click(|agenda: &mut Agenda, key: &str, cx| {
                    key.clone_into(&mut agenda.chosen);
                    cx.add(&CHOSEN);
                    Ok(())
                }),
            chosen: Label::new(|agenda: &Agenda| agenda.chosen.clone()).handle(CHOSEN),
        })
    }
}

/// Marks as `window.found` the link or event whose text starts with `text`, for [`Tab::click`] to find as `#found`.
async fn mark(tab: &Tab, text: &str) {
    tab.run(&format!(
        "document.getElementById('found')?.removeAttribute('id'); \
         [...document.querySelectorAll('.antilia-event-calendar a')].find((a) => a.textContent.startsWith('{text}')).id = 'found'"
    ))
    .await;
}

/// The left, top, width and height of the event `title`, in hundredths of its day's width and in hours of its scale.
async fn place(tab: &Tab, title: &str) -> [f64; 4] {
    tab.eval(&format!(
        "(() => {{ \
            const event = [...document.querySelectorAll('.antilia-event-calendar-lanes > li')] \
                .find((li) => li.textContent.startsWith('{title}')); \
            const [box, lanes] = [event, event.parentElement].map((element) => element.getBoundingClientRect()); \
            const hour = document.querySelector('.antilia-event-calendar-scale div').getBoundingClientRect().height; \
            return [(box.left - lanes.left) / lanes.width * 100, (box.top - lanes.top) / hour, \
                box.width / lanes.width * 100, box.height / hour]; \
        }})()"
    ))
    .await
}

fn assert_place(title: &str, place: [f64; 4], expected: [f64; 4]) {
    for (is, should) in place.iter().zip(expected) {
        assert!((is - should).abs() < 0.05, "{title} is at {place:?}, not {expected:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn events_are_at_their_hours_side_by_side_and_the_links_change_the_view() {
    let texts = Texts::builder().widget_texts(&["en"]).build().expect("the texts read");
    let app = App::builder()
        .mount::<AgendaPage>("/agenda")
        .texts(texts)
        .widgets()
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/agenda")).await;
    tab.wait_for("window.Bails !== undefined && document.querySelector('.antilia-event-calendar--month') !== null")
        .await;
    tab.run("window.same = true").await;

    mark(&tab, "Week").await;
    tab.click("#found").await;
    tab.wait_for("document.querySelector('.antilia-event-calendar--week') !== null")
        .await;
    // The scale starts at 8.
    assert_place("Standup", place(&tab, "Standup").await, [0.0, 1.0, 50.0, 1.0]);
    assert_place("Review", place(&tab, "Review").await, [50.0, 1.5, 50.0, 1.25]);
    assert_place("Lunch", place(&tab, "Lunch").await, [0.0, 5.0, 100.0, 1.0]);
    assert_place(
        "Flight",
        place(&tab, "Flight").await,
        [0.0, 8.0 + 5.0 / 60.0, 100.0, 55.0 / 60.0],
    );

    mark(&tab, "Review").await;
    tab.click("#found").await;
    tab.wait_for("document.querySelector('p').textContent === 'review'")
        .await;

    mark(&tab, "Day").await;
    tab.click("#found").await;
    tab.wait_for("document.querySelectorAll('.antilia-event-calendar-day').length === 1")
        .await;
    assert_place("Review", place(&tab, "Review").await, [50.0, 1.5, 50.0, 1.25]);
    assert!(tab.eval::<bool>("window.same === true").await, "no page was loaded");
    assert_eq!(browser.take_violations(), Vec::<String>::new());
    browser.close().await;
}
