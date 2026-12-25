//! The time field (#370) and the zoned date picker (#371) in a browser: the clock's hour, minute and AM or PM written
//! into the `<input type="time">` and taken by the server as they change, a clock that holds no time emptying it; the
//! zoned date picker's calendar, with no Now, and its zone; and the page without scripts, where the `<input>` is the
//! field.

use antilia_widgets::{TimeField, WidgetTextsExt, WidgetsExt, ZonedDatePicker};
use axum::Router;
use bails::{
    App, Button, Component, ComponentExt, FeedbackPanel, Form, Handle, Label, Mode, Page, PageContext, Result, Texts,
    lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, by_path};
use chrono::{DateTime, FixedOffset, NaiveTime, Utc};
use serde::{Deserialize, Serialize};

const SAID: Handle = Handle::new();

#[template("time_field_page.html")]
struct TimesView;

#[derive(Default, Serialize, Deserialize)]
struct Times {
    opens: Option<NaiveTime>,
    starts: Option<DateTime<Utc>>,
    said: String,
}

fn shown<T: ToString>(value: Option<T>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

fn zone(_: &Times) -> FixedOffset {
    FixedOffset::east_opt(3600).expect("an offset")
}

struct TimesPage;

impl Page for TimesPage {
    type Params = ();
    type State = Times;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Times> {
        Ok(Times {
            opens: NaiveTime::from_hms_opt(9, 15, 0),
            starts: "2027-02-14T08:30:00Z".parse().ok(),
            ..Times::default()
        })
    }

    fn build(_times: &Times) -> Box<dyn Component<Times>> {
        Box::new(TimesView {
            said: Label::new(|times: &Times| times.said.clone()).handle(SAID),
            messages: FeedbackPanel::new().with_markup_id(),
            form: Form::new(times_view::Form {
                opens: TimeField::new(lens!(Times => opens)).minute_step(15).on_update(
                    "change",
                    |times: &mut Times, cx| {
                        times.said = format!("opens {}", shown(times.opens));
                        cx.add(&SAID);
                    },
                ),
                starts: ZonedDatePicker::new(lens!(Times => starts), zone).on_update(
                    "change",
                    |times: &mut Times, cx| {
                        times.said = format!("starts {}", shown(times.starts));
                        cx.add(&SAID);
                    },
                ),
                send: Button::new(|times: &mut Times, _| {
                    times.said = format!("sent {} / {}", shown(times.opens), shown(times.starts));
                }),
            }),
        })
    }
}

async fn serve() -> Server {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<TimesPage>("/times")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

/// The JavaScript expression of the element of id `id`.
fn element(id: &str) -> String {
    format!("document.getElementById({id:?})")
}

fn in_field(path: &str, class: &str) -> String {
    format!("{} .{class}", by_id(&format!("bails-{path}")))
}

async fn said(tab: &Tab, text: &str) {
    tab.wait_for(&format!(
        "document.querySelector({:?})?.textContent === {text:?}",
        by_path("said")
    ))
    .await;
}

/// Empties the clock's field `class` of the time field at `path` and types `text` into it.
async fn type_into(tab: &Tab, path: &str, class: &str, text: &str) {
    tab.click(&in_field(path, class)).await;
    tab.run(&format!("document.querySelector({:?}).select()", in_field(path, class)))
        .await;
    tab.type_text(text).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_clock_writes_its_time_into_the_input_and_the_server_takes_it() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/times")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    let native = element("bails-form:opens-control");
    assert_eq!(tab.eval::<String>(&format!("{native}.value")).await, "09:15");

    type_into(&tab, "form:opens", "antilia-datepicker-hour", "11").await;
    assert_eq!(tab.eval::<String>(&format!("{native}.value")).await, "11:15");
    type_into(&tab, "form:opens", "antilia-datepicker-minute", "45").await;
    tab.press("Tab").await;
    said(&tab, "opens 11:45:00").await;

    // The afternoon.
    tab.click(&in_field("form:opens", "antilia-datepicker-period")).await;
    said(&tab, "opens 23:45:00").await;
    assert_eq!(
        tab.text(&in_field("form:opens", "antilia-datepicker-period")).await,
        "PM"
    );

    // No hour, no time.
    type_into(&tab, "form:opens", "antilia-datepicker-hour", "13").await;
    tab.press("Tab").await;
    said(&tab, "opens ").await;
    assert_eq!(tab.eval::<String>(&format!("{native}.value")).await, "");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_zoned_date_picker_shows_its_zone_and_its_calendar_has_no_now() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/times")).await;
    tab.wait_for(
        "window.Bails !== undefined && document.readyState === 'complete' && \
         document.getElementById('bails-form:starts-control').getAttribute('aria-hidden') === 'true'",
    )
    .await;
    assert_eq!(
        tab.text(&in_field("form:starts", "antilia-datepicker-zone")).await,
        "+01:00"
    );
    assert_eq!(
        tab.value(&by_id("bails-form:starts-control-text")).await,
        "02/14/2027, 09:30 AM"
    );

    tab.click(&in_field("form:starts", "antilia-datepicker-toggle")).await;
    tab.wait_for(&format!(
        "{}.matches(':popover-open')",
        element("bails-form:starts-control-calendar")
    ))
    .await;
    assert!(
        !tab.eval::<bool>("!!document.querySelector('#bails-form\\\\:starts .antilia-datepicker-today')")
            .await
    );
    tab.click(&in_field("form:starts", "antilia-datepicker-clear")).await;
    said(&tab, "starts ").await;

    tab.click(&by_id("bails-form:starts-control-text")).await;
    tab.type_text("02/15/2027, 10:00 PM").await;
    tab.press("Tab").await;
    said(&tab, "starts 2027-02-15 21:00:00 UTC").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_scripts_the_input_is_the_time_field() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open_without_scripts(&server.url("/times")).await;

    let shows = |selector: String| {
        format!(
            "(() => {{ const box = document.querySelector({selector:?}).getBoundingClientRect(); \
             return box.width > 20 && box.height > 10; }})()"
        )
    };
    assert!(
        tab.eval::<bool>(&shows(by_id("bails-form:opens-control"))).await,
        "the <input> shows"
    );
    assert!(
        !tab.eval::<bool>(&shows(in_field("form:opens", "antilia-datepicker-clock")))
            .await,
        "the clock does not"
    );
    assert!(
        tab.eval::<bool>(&shows(in_field("form:starts", "antilia-datepicker-zone")))
            .await,
        "the zone shows"
    );
    tab.run(&format!(
        "{}.value = '18:30'; {}.value = '2027-03-02T10:30';",
        element("bails-form:opens-control"),
        element("bails-form:starts-control")
    ))
    .await;
    tab.run(&format!("document.querySelector({:?}).focus()", by_path("form:send")))
        .await;
    tab.press("Enter").await;
    said(&tab, "sent 18:30:00 / 2027-03-02 09:30:00 UTC").await;
    assert!(server.ajax().is_empty(), "no Ajax without scripts");
    browser.close().await;
}
